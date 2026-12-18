#!/usr/bin/env python3
"""Matched complete proofs; compact repeated descriptors, linear verifier."""
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import statistics
import subprocess
import sys
import time


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write_json(path, value):
    Path(path).write_text(json.dumps(value, indent=2) + "\n")


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    def interrupt(signum, frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, interrupt)
    if len(sys.argv) not in [3, 4]:
        raise SystemExit("usage: repeated_blocks_run.py RUNTIME_MANIFEST FRESH_OUTPUT [CONDITIONS]")
    root = Path(__file__).resolve().parents[2]
    manifest_path = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=False)
    runtime = json.loads(manifest_path.read_text())
    libraries = {row["target"]: Path(row["frozen"]) for row in runtime["libraries"]}
    for row in runtime["libraries"]:
        assert digest(row["frozen"]) == row["sha256"], row["frozen"]
    paths = [
        "benchmarks/word-chiplets/repeated_blocks_matrix.rs",
        "benchmarks/word-chiplets/repeated_blocks_run.py",
        "benchmarks/word-chiplets/mixed_add_and.rs",
        "benchmarks/word-chiplets/old_new_add.rs",
        "benchmarks/common-layer-profile/support/profile.rs",
    ]
    command = [
        "rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "target-cpu=native",
        str(root / paths[0]),
    ]
    for alias, target in [
        ("rcs", "rcs"), ("parallel", "experimental_parallel"),
        ("primitives", "experimental_primitives"), ("rayon", "rayon"),
        ("serde_json", "serde_json"), ("tracing", "tracing"),
        ("leanvm_verifier", "verifier"),
    ]:
        command.extend(["--extern", f"{alias}={libraries[target]}"])
    command.extend(["-L", f"dependency={libraries['rcs'].parent}", "-o", str(out / "comparison")])
    manifest = {
        "scope": __doc__,
        "driver_source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        "runtime_source_commit": runtime["compiled_source_commit"],
        "runtime_manifest_sha256": digest(manifest_path),
        "driver_source_sha256": {p: digest(root / p) for p in paths},
        "libraries": runtime["libraries"], "compile": command,
        "native_workers": 4, "rayon_workers": 4, "allocator": "system",
        "address_space_limit_bytes": 24 << 30, "runs": [],
    }
    build = subprocess.run(command, capture_output=True, text=True)
    (out / "build.log").write_text(build.stdout + build.stderr)
    manifest["compile_returncode"] = build.returncode
    write_json(out / "manifest.json", manifest)
    if build.returncode:
        raise RuntimeError(build.stderr)
    manifest["executable_sha256"] = digest(out / "comparison")
    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = "4"
    available = ["few_large", "many_small", "skewed", "million_add"]
    conditions = sys.argv[3].split(",") if len(sys.argv) == 4 else available
    if not conditions or len(set(conditions)) != len(conditions) or any(c not in available for c in conditions):
        raise ValueError("conditions must be a nonempty distinct subset of the four known workloads")
    manifest["conditions"] = conditions
    for condition in conditions:
        command = [str(out / "comparison"), str(out / condition), condition]
        start = time.monotonic()
        with (out / f"{condition}.log").open("w") as log:
            child = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT,
                                     preexec_fn=limit_memory)
            try:
                _, status, usage = os.wait4(child.pid, 0)
                child.returncode = os.waitstatus_to_exitcode(status)
            except BaseException:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
                raise
        manifest["runs"].append({
            "condition": condition, "run": command, "returncode": child.returncode,
            "wall_seconds": time.monotonic() - start, "whole_child_peak_rss_kib": usage.ru_maxrss,
        })
        write_json(out / "manifest.json", manifest)
        if child.returncode:
            raise RuntimeError((out / f"{condition}.log").read_text())
    reports = [json.loads((out / c / "report.json").read_text()) for c in conditions]
    mixed_reports = [r for r in reports if r["condition"] != "million_add"]
    for salt in range(5):
        if mixed_reports:
            assert len({s["checksum_noncryptographic"] for r in mixed_reports
                        for s in r["samples"] if s["salt"] == salt}) == 1
    backends = reports[0]["backends"]
    for report in reports:
        for backend in backends:
            assert sorted(s["position"] for s in report["samples"]
                          if s["backend"] == backend and not s["warmup"]) == [0, 1, 2, 3]
    retained = Path("/home/codex/work/evm-message-proof-artifacts/word-chiplets/mixed-matrix-v1")
    identical = 0
    for condition in (c for c in conditions if c != "million_add"):
        for current, previous in [("old_rs64", "old_rs64"),
                                  ("dyadic_factored", "direct_word"),
                                  ("dyadic_staged", "staged_word")]:
            for salt in range(4):
                prior = retained / condition / "proofs" / f"{previous}-{salt}.proof"
                actual = out / condition / "proofs" / f"{current}-{salt}.proof"
                assert prior.read_bytes() == actual.read_bytes(), str(actual)
                identical += 1
    manifest["measured_position_balance_checked"] = True
    manifest["canonical_mixed_inputs_match"] = True
    manifest["retained_old_and_dyadic_proofs_byte_identical"] = identical
    manifest["proof_sha256"] = {str(p.relative_to(out)): digest(p)
                                for p in out.glob("*/proofs/*.proof")}
    write_json(out / "manifest.json", manifest)

    def stats(values):
        return {"min": min(values), "median": statistics.median(values), "max": max(values)}

    summary = {"scope": __doc__, "phase_medians_do_not_sum_to_outer_median": True,
               "conditions": {}}
    for condition, report in zip(conditions, reports):
        cells = {}
        for backend in backends:
            samples = [s for s in report["samples"] if s["backend"] == backend and not s["warmup"]]
            cell = {k: stats([s[k] for s in samples]) for k in ["prove_ms", "verify_ms", "proof_bytes"]}
            if backend == "old_rs64":
                cell["packing_ms"] = stats([s["packing_ms"] for s in samples])
            else:
                fields = [k for k, v in samples[0]["profile"].items()
                          if isinstance(v, (float, int)) and not isinstance(v, bool)]
                cell["profile"] = {k: stats([s["profile"][k] for s in samples]) for k in fields}
            cells[backend] = cell
        summary["conditions"][condition] = {"primary_words": report["primary_words"], "cells": cells}
    summary["complete_sampled_proofs"] = sum(r["complete_valid_proofs"] for r in reports)
    summary["diagnostic_byte_identical"] = sum(r["diagnostic_byte_identical"] for r in reports)
    summary["actual_false_proof_rejections"] = sum(r["actual_false_proof_rejections"] for r in reports)
    summary["trailing_rejections"] = sum(r["trailing_rejections"] for r in reports)
    summary["wrong_transport_key_rejections"] = sum(r["wrong_transport_key_rejections"] for r in reports)
    write_json(out / "summary.json", summary)
    print(json.dumps({c: {b: round(v["prove_ms"]["median"], 3) for b, v in r["cells"].items()}
                      for c, r in summary["conditions"].items()}, indent=2))


if __name__ == "__main__":
    main()
