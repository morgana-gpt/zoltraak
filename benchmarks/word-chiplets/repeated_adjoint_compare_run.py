#!/usr/bin/env python3
"""Alternate complete proofs between two warmed, attached repeated-map runtimes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import statistics
import subprocess
import time


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def save(path, value):
    Path(path).write_text(json.dumps(value, indent=2) + "\n")


def interrupted(signum, frame):
    raise KeyboardInterrupt(f"interrupted by signal {signum}")


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def close_children(processes, logs, completed):
    previous = {s: signal.signal(s, signal.SIG_IGN) for s in [signal.SIGINT, signal.SIGTERM]}
    usage = {}
    try:
        if not completed:
            for process in processes.values():
                try:
                    os.kill(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
        for process in processes.values():
            if process.stdin and not process.stdin.closed:
                try:
                    process.stdin.close()
                except (BrokenPipeError, OSError):
                    pass
        pending = dict(processes)
        deadline = time.monotonic() + 5
        while pending:
            for label, process in list(pending.items()):
                pid, status, info = os.wait4(process.pid, os.WNOHANG)
                if pid:
                    process.returncode = os.waitstatus_to_exitcode(status)
                    usage[label] = {"returncode": process.returncode, "peak_rss_kib": info.ru_maxrss}
                    process.stdout.close()
                    logs[label].close()
                    del pending[label]
            if pending and time.monotonic() >= deadline:
                for process in pending.values():
                    try:
                        process.kill()
                    except ProcessLookupError:
                        pass
            if pending:
                time.sleep(0.01)
    finally:
        for log in logs.values():
            if not log.closed:
                log.close()
        for signum, handler in previous.items():
            signal.signal(signum, handler)
    return usage


def main():
    for signum in [signal.SIGINT, signal.SIGTERM]:
        signal.signal(signum, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--conditions", default="few_large,million_add")
    parser.add_argument("--anchors", type=Path, default=Path(
        "/home/codex/work/evm-message-proof-artifacts/word-chiplets/repeated-block-matched-v1"))
    arguments = parser.parse_args()
    known = ["few_large", "many_small", "skewed", "million_add"]
    conditions = arguments.conditions.split(",")
    if not conditions or len(set(conditions)) != len(conditions) or any(c not in known for c in conditions):
        raise ValueError("conditions must be a distinct nonempty subset of the four known workloads")
    root = Path(__file__).resolve().parents[2]
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    paths = ["benchmarks/word-chiplets/repeated_adjoint_compare.rs",
             "benchmarks/word-chiplets/repeated_adjoint_compare_run.py",
             "benchmarks/word-chiplets/old_new_add.rs", "benchmarks/word-chiplets/mixed_add_and.rs",
             "benchmarks/common-layer-profile/support/profile.rs"]
    manifest = {"scope": __doc__, "driver_source_commit": subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        "driver_sha256": {p: sha(root / p) for p in paths}, "runtimes": [], "conditions": [],
        "allocator": "system", "native_workers_per_child": 4, "rayon_workers_per_child": 4,
        "address_space_cap_per_child_bytes": 24 << 30}
    binaries = {}
    for label, path in [("reference", arguments.reference), ("candidate", arguments.candidate)]:
        runtime = json.loads(path.read_text())
        for library in runtime["libraries"]:
            assert sha(library["frozen"]) == library["sha256"], library["frozen"]
        libraries = {r["target"]: r["frozen"] for r in runtime["libraries"]}
        command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native", str(root / paths[0])]
        for alias, target in [("rcs", "rcs"), ("parallel", "experimental_parallel"),
                              ("primitives", "experimental_primitives"), ("rayon", "rayon"),
                              ("serde_json", "serde_json"), ("tracing", "tracing"),
                              ("leanvm_verifier", "verifier")]:
            command.extend(["--extern", f"{alias}={libraries[target]}"])
        for directory in sorted({str(Path(r["frozen"]).parent) for r in runtime["libraries"]}):
            command.extend(["-L", f"dependency={directory}"])
        binary = output / f"{label}-prover"
        command.extend(["-o", str(binary)])
        built = subprocess.run(command, capture_output=True, text=True)
        (output / f"{label}-build.log").write_text(built.stdout + built.stderr)
        manifest["runtimes"].append({"label": label, "compiled_source_commit": runtime["compiled_source_commit"],
            "runtime_manifest_sha256": sha(path), "libraries": runtime["libraries"], "compile": command,
            "returncode": built.returncode, "executable_sha256": sha(binary) if built.returncode == 0 else None})
        save(output / "manifest.json", manifest)
        if built.returncode:
            raise RuntimeError(built.stderr)
        binaries[label] = binary
    totals = {"sampled_valid_proofs": 0, "byte_identical_diagnostics": 0,
              "actual_false_proof_rejections": 0, "identical_runtime_stream_pairs": 0,
              "identical_retained_reference_streams": 0, "trailing_rejections": 0}
    summaries = {}
    environment = {**os.environ, "RAYON_NUM_THREADS": "4"}
    labels = ["reference", "candidate"]
    for condition in conditions:
        directory = output / condition
        directory.mkdir()
        processes, logs, ready = {}, {}, {}
        samples, diagnostics, negatives, orders = [], [], [], []
        completed = False

        def receive(label):
            line = processes[label].stdout.readline()
            if not line:
                raise RuntimeError(f"child {condition}/{label} closed stdout; inspect its stderr log")
            return json.loads(line)

        def request(label, identifier, salt, trace=False, corruption=None):
            token = {"id": identifier, "salt": salt, "trace": trace, "corruption": corruption}
            processes[label].stdin.write(json.dumps(token) + "\n")
            processes[label].stdin.flush()
            response = receive(label)
            assert response["id"] == identifier and response["accepted"] == (corruption is None)
            if corruption is None:
                assert response["trailing_rejected"]
                totals["trailing_rejections"] += 1
            response["backend"] = label
            return response

        try:
            for label in labels:
                logs[label] = (directory / f"{label}.stderr").open("w")
                processes[label] = subprocess.Popen([str(binaries[label]), str(directory / label), condition],
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=logs[label], text=True,
                    bufsize=1, env=environment, preexec_fn=cap)
                ready[label] = receive(label)
                assert ready[label]["ready"]
                assert ready[label]["native_workers"] == ready[label]["rayon_workers"] == 4
            for field in ["counts", "primary_words", "log_inv_rate", "challenge_field_bits",
                          "pinned_round_target_bits", "ood_grinding_bits", "batch_grinding_bits"]:
                assert ready["reference"][field] == ready["candidate"][field], field
            for salt in range(5):
                order = [labels[(salt + known.index(condition) + position) % 2] for position in range(2)]
                orders.append({"salt": salt, "order": order})
                pair = {}
                for position, label in enumerate(order):
                    response = request(label, f"salt{salt}", salt)
                    response.update(position=position, warmup=salt == 0)
                    samples.append(response)
                    pair[label] = response
                    print(json.dumps({"condition": condition, "backend": label, "salt": salt,
                                      "prove_ms": response["prove_ms"]}), flush=True)
                assert pair["reference"]["checksum_noncryptographic"] == pair["candidate"]["checksum_noncryptographic"]
                assert Path(pair["reference"]["proof_file"]).read_bytes() == Path(pair["candidate"]["proof_file"]).read_bytes()
                anchor = arguments.anchors / condition / "proofs" / f"repeated_blocks-{salt}.proof"
                assert anchor.read_bytes() == Path(pair["reference"]["proof_file"]).read_bytes()
                totals["identical_runtime_stream_pairs"] += 1
                totals["identical_retained_reference_streams"] += 1
                totals["sampled_valid_proofs"] += 2
            for label in labels:
                response = request(label, "diag1", 1, trace=True)
                assert Path(response["proof_file"]).read_bytes() == (directory / label / "salt1.proof").read_bytes()
                diagnostics.append(response)
                totals["byte_identical_diagnostics"] += 1
            assert (directory / "reference/diag1.proof").read_bytes() == (directory / "candidate/diag1.proof").read_bytes()
            totals["identical_runtime_stream_pairs"] += 1
            reasons = ["wrong_add", "wrong_nonce"] if condition == "million_add" else ["wrong_add", "wrong_and", "wrong_nonce"]
            for reason in reasons:
                pair = {}
                for label in labels:
                    response = request(label, "false-" + reason.replace("_", "-"), 1, corruption=reason)
                    negatives.append(response)
                    pair[label] = response
                    totals["actual_false_proof_rejections"] += 1
                assert Path(pair["reference"]["proof_file"]).read_bytes() == Path(pair["candidate"]["proof_file"]).read_bytes()
                totals["identical_runtime_stream_pairs"] += 1
            completed = True
        finally:
            usage = close_children(processes, logs, completed)
        for label in labels:
            assert usage[label]["returncode"] == 0
            assert sorted(s["position"] for s in samples if s["backend"] == label and not s["warmup"]) == [0, 0, 1, 1]
        report = {"scope": __doc__, "condition": condition, "ready": ready, "samples": samples,
                  "diagnostics": diagnostics, "negative_controls": negatives, "orders": orders,
                  "child_usage": usage, "warmups_per_runtime": 1, "measurements_per_runtime": 4}
        save(directory / "report.json", report)
        summaries[condition] = {}
        for label in labels:
            selected = [s for s in samples if s["backend"] == label and not s["warmup"]]
            summaries[condition][label] = {field: {"min": min(s[field] for s in selected),
                "median": statistics.median(s[field] for s in selected), "max": max(s[field] for s in selected)}
                for field in ["prove_ms", "verify_ms", "proof_bytes"]}
        manifest["conditions"].append({"condition": condition, "child_usage": usage})
        save(output / "manifest.json", manifest)
    manifest.update(totals)
    manifest["proof_sha256"] = {str(p.relative_to(output)): sha(p) for p in output.glob("*/*/*.proof")}
    save(output / "manifest.json", manifest)
    save(output / "summary.json", {"scope": __doc__, "conditions": summaries, **totals})
    print(json.dumps(summaries, indent=2))


if __name__ == "__main__":
    main()
