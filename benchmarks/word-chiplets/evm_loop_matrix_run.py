#!/usr/bin/env python3
"""Balanced connected-EVM transport timings using one exact frozen runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def bounded():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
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
    source = Path(__file__).with_name("evm_loop_matrix.rs").resolve()
    command = ["rustc", "--edition=2024", "-O", str(source)]
    for target, alias in [("rcs", "rcs"), ("serde_json", "serde_json"), ("experimental_parallel", "parallel")]:
        library, = [library for library in libraries if library["target"] == target]
        command += ["--extern", f"{alias}={library['frozen']}"]
    executable = output / "evm-loop-matrix"
    command += ["-L", f"dependency={Path(libraries[0]['frozen']).parent}", "-o", str(executable)]
    commands = [command]
    with (output/"build.log").open("w") as log:
        subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT)
    results = []
    for iterations in map(int, arguments.iterations.split(",")):
        destination = output / str(iterations)
        command = ["/usr/bin/time", "-v", str(executable), str(arguments.catalogue.resolve()), str(destination), str(iterations)]
        commands.append(command)
        with (output/f"run-{iterations}.log").open("w") as log:
            subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT,
                           env={**os.environ,"RAYON_NUM_THREADS":"4"}, preexec_fn=bounded)
        report = json.loads((destination/"report.json").read_text())
        assert report["measured_order_balanced"] and len(report["rounds"]) == 5
        proofs = []
        for round in report["rounds"]:
            assert round["opcode_visits"] == 13*iterations+4
            assert round["gas_used"] == 44*iterations+8
            for sample in round["samples"]:
                assert sample["accepted"]
                proof = destination/sample["proof_file"]
                assert proof.stat().st_size == sample["proof_bytes"]
                proofs.append({"path":str(proof),"sha256":sha(proof)})
        results.append({"iterations":iterations,"report":str(destination/"report.json"),
                        "sha256":sha(destination/"report.json"),"proofs":proofs,"summary":report["summary"]})
    manifest = {"runtime_source_commit":source_commit,"runtime_manifest":str(arguments.runtime_manifest.resolve()),
                "runtime_manifest_sha256":sha(arguments.runtime_manifest),"libraries":libraries,
                "catalogue":str(arguments.catalogue.resolve()),"catalogue_sha256":sha(arguments.catalogue),
                "sources":{str(path):sha(path) for path in [source,source.with_name("evm_loop_trace.rs"),Path(__file__).resolve()]},
                "commands":commands,"results":results,"sampled_complete_proofs":len(results)*20,
                "note":"One warmup and four balanced measurements per mode; no changed backend/security settings. Process RSS includes all four keys, compilation and witness generation and is not per-backend RSS."}
    (output/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    print(json.dumps({"status":"passed","complete_proofs":len(results)*20,"output":str(output)}))


if __name__ == "__main__":
    main()
