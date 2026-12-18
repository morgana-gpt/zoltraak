#!/usr/bin/env python3
"""Build the connected EVM fixture against exact frozen prover libraries.

This is a bounded proof/trace gate, not a warmed comparative timing study.
No backend crate or Lean module is compiled. Reports retain source/library
digests, complete proving profiles and actual false-proof outcomes.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def bounded():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("runtime_manifest", type=Path)
    parser.add_argument("catalogue", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--iterations", default="1,3,65")
    parser.add_argument("--modes", default="direct,staged")
    parser.add_argument("--enable-fused", action="store_true")
    parser.add_argument("--trace-only", action="store_true")
    arguments = parser.parse_args()
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    runtime = json.loads(arguments.runtime_manifest.read_text())
    runtime_source_commit = runtime.get("compiled_source_commit", runtime.get("source_commit"))
    if runtime_source_commit is None:
        raise RuntimeError("Frozen runtime manifest has no compiled source identity")
    libraries = runtime["libraries"]
    for library in libraries:
        if digest(Path(library["frozen"])) != library["sha256"]:
            raise RuntimeError(f"Frozen library changed: {library['frozen']}")
    source = Path(__file__).with_name("evm_loop.rs").resolve()
    command = ["rustc", "--edition=2024", "-O", "--check-cfg=cfg(has_fused)", str(source)]
    if arguments.enable_fused:
        command += ["--cfg", "has_fused"]
    for target, alias in [("rcs", "rcs"), ("serde_json", "serde_json"), ("experimental_parallel", "parallel")]:
        candidates = [library for library in libraries if library["target"] == target]
        if len(candidates) != 1:
            raise RuntimeError(f"Expected one frozen library for {target}")
        command += ["--extern", f"{alias}={candidates[0]['frozen']}"]
    executable = output / "evm-loop"
    command += ["-L", f"dependency={Path(libraries[0]['frozen']).parent}", "-o", str(executable)]
    commands = [command]
    with (output / "build.log").open("w") as log:
        subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT)
    results = []
    for iterations in map(int, arguments.iterations.split(",")):
        for mode in arguments.modes.split(","):
            destination = output / f"{mode}-{iterations}"
            command = [str(executable), str(arguments.catalogue.resolve()), str(destination),
                       str(iterations), "19", mode, "trace-only" if arguments.trace_only else "controls"]
            commands.append(command)
            with (output / f"{mode}-{iterations}.log").open("w") as log:
                subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT,
                               env={**os.environ, "RAYON_NUM_THREADS": "4"}, preexec_fn=bounded)
            result = json.loads((destination / "report.json").read_text())
            assert result["opcode_visits"] == 13 * iterations + 4
            assert result["gas_used"] == 44 * iterations + 8
            if not arguments.trace_only:
                assert result["accepted"]
                assert len(result["negative_controls"]) == 3
                assert all(control.get("rejected") or control.get("rejected_before_proof")
                           for control in result["negative_controls"])
            results.append({"mode":mode, "iterations":iterations, "report":str(destination/"report.json"),
                            "sha256":digest(destination/"report.json")})
    manifest = {"runtime_manifest":str(arguments.runtime_manifest.resolve()),
                "runtime_manifest_sha256":digest(arguments.runtime_manifest),
                "runtime_source_commit":runtime_source_commit,
                "catalogue":str(arguments.catalogue.resolve()),"catalogue_sha256":digest(arguments.catalogue),
                "sources":{str(path):digest(path) for path in [source, source.with_name("evm_loop_trace.rs"), Path(__file__).resolve()]},
                "libraries":libraries,"commands":commands,"results":results,
                "scope":"Bounded connected EVM execution proof gate; these are not warmed comparative timings."}
    (output/"manifest.json").write_text(json.dumps(manifest, indent=2)+"\n")
    print(json.dumps({"gate":"passed", "cases":len(results), "output":str(output)}))


if __name__ == "__main__":
    main()
