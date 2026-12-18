#!/usr/bin/env python3
"""Balanced repeated-block versus dyadic connected-EVM timings on one frozen runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def bounded():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def run_attached(command, log, environment):
    """Retain process usage, and terminate/wait on cancellation or failure."""
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                             env=environment, preexec_fn=bounded, start_new_session=True)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    except BaseException:
        try:
            os.killpg(child.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
        raise
    if child.returncode != 0:
        raise subprocess.CalledProcessError(child.returncode, command)
    return {"exit_code":child.returncode,"max_rss_kib":usage.ru_maxrss,
            "user_seconds":usage.ru_utime,"system_seconds":usage.ru_stime}


def main():
    def interrupt(signum, frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, interrupt)
    parser = argparse.ArgumentParser()
    parser.add_argument("runtime_manifest", type=Path)
    parser.add_argument("catalogue", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--iterations", default="1024,2048,3072,4096")
    arguments = parser.parse_args()
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    runtime = json.loads(arguments.runtime_manifest.read_text())
    source_commit = runtime.get("compiled_source_commit", runtime.get("source_commit"))
    if not source_commit:
        raise RuntimeError("Frozen runtime lacks its source identity")
    libraries = runtime["libraries"]
    for library in libraries:
        if sha(Path(library["frozen"])) != library["sha256"]:
            raise RuntimeError(f"Frozen library changed: {library['frozen']}")
    catalogue = json.loads(arguments.catalogue.read_text())
    assert len(catalogue) == 379, "requires the complete 379-source catalogue"
    source = Path(__file__).with_name("repeated_blocks_evm.rs").resolve()
    command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source)]
    for target, alias in [("rcs", "rcs"), ("serde_json", "serde_json"), ("experimental_parallel", "parallel"),
                          ("sha2", "sha2"), ("rayon", "rayon")]:
        library, = [library for library in libraries if library["target"] == target]
        command += ["--extern", f"{alias}={library['frozen']}"]
    executable = output / "repeated-blocks-evm"
    command += ["-L", f"dependency={Path(libraries[0]['frozen']).parent}", "-o", str(executable)]
    commands = [command]
    with (output/"build.log").open("w") as log:
        subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT)
    results = []
    environment = {**os.environ,"RAYON_NUM_THREADS":"4"}
    for iterations in map(int, arguments.iterations.split(",")):
        destination = output / str(iterations)
        command = [str(executable), str(arguments.catalogue.resolve()), str(destination), str(iterations)]
        commands.append(command)
        with (output/f"run-{iterations}.log").open("w") as log:
            usage = run_attached(command, log, environment)
        report = json.loads((destination/"report.json").read_text())
        assert report["measured_order_balanced"] and len(report["rounds"]) == 5
        assert report["source_count"] == 379 and report["declared_zero_visit_be_sources"]
        assert report["native_workers"] == report["rayon_workers"] == 4
        assert len(report["diagnostics"]) == 4
        assert all(item["plain_profiled_byte_identical"] for item in report["diagnostics"])
        assert len(report["negative_controls"]) == 12
        proofs = []
        for round in report["rounds"]:
            assert round["opcode_visits"] == 13*iterations+4
            assert round["gas_used"] == 44*iterations+8
            boundary = destination/round["boundary_file"]
            assert sha(boundary) == round["boundary_sha256"]
            assert len({(sample["profile"]["primary_words"],sample["profile"]["live_image_words"],
                         sample["profile"]["padded_image_words"]) for sample in round["samples"]}) == 1
            for sample in round["samples"]:
                assert sample["accepted"]
                proof = destination/sample["proof_file"]
                assert proof.stat().st_size == sample["proof_bytes"]
                proofs.append({"path":str(proof),"sha256":sha(proof)})
        for control in report["negative_controls"]:
            assert control.get("rejected") or control.get("rejected_before_proof")
            if control["generated_false_proof"]:
                proof = destination/control["proof_file"]
                assert proof.stat().st_size == control["proof_bytes"]
                proofs.append({"path":str(proof),"sha256":sha(proof),"false_reason":control["reason"]})
        results.append({"iterations":iterations,"report":str(destination/"report.json"),
                        "sha256":sha(destination/"report.json"),"proofs":proofs,"summary":report["summary"],
                        "process_usage":usage})
        print(json.dumps({"iterations":iterations,"complete_samples":20,"plain_profiled_checks":4,
                          "negative_controls":12,"summary":report["summary"]}),flush=True)
    manifest = {"runtime_source_commit":source_commit,"runtime_manifest":str(arguments.runtime_manifest.resolve()),
                "runtime_manifest_sha256":sha(arguments.runtime_manifest),"libraries":libraries,
                "catalogue":str(arguments.catalogue.resolve()),"catalogue_sha256":sha(arguments.catalogue),
                "sources":{str(path):sha(path) for path in [source,source.with_name("evm_loop_trace.rs"),Path(__file__).resolve()]},
                "commands":commands,"results":results,"sampled_complete_proofs":len(results)*20,
                "plain_profiled_identical_proofs":len(results)*4,"negative_controls":len(results)*12,
                "native_workers":4,"rayon_workers":4,"allocator":"System","address_space_cap_bytes":24<<30,
                "note":"One warmup and four balanced measurements per mode; no changed backend/security settings. Process RSS includes all four keys, compilation and witness generation and is not per-backend RSS."}
    (output/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    print(json.dumps({"status":"passed","complete_proofs":len(results)*20,"output":str(output)}))


if __name__ == "__main__":
    main()
