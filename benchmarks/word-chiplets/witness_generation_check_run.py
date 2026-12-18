#!/usr/bin/env python3
"""Frozen exact-generation gate and one bounded paired generation comparison."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import statistics
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def bounded():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("reference_manifest", type=Path)
    parser.add_argument("candidate_manifest", type=Path)
    parser.add_argument("catalogue", type=Path)
    parser.add_argument("fresh_output", type=Path)
    args = parser.parse_args()
    out = args.fresh_output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    sources = Path(__file__).resolve().parent
    manifests = {}
    for name, path in [("reference", args.reference_manifest), ("candidate", args.candidate_manifest)]:
        manifests[name] = json.loads(path.read_text())
        for library in manifests[name]["libraries"]:
            assert sha(Path(library["frozen"])) == library["sha256"], library

    def library(mode, target):
        matches = [item for item in manifests[mode]["libraries"] if item["target"] == target]
        assert len(matches) == 1, (mode, target, matches)
        return matches[0]["frozen"]

    commands = []
    runs = []

    def build(name, source, aliases):
        command = ["rustc", "--edition=2024", "-O", "--check-cfg=cfg(has_fused)", str(sources / source)]
        if source == "witness_generation_profile.rs":
            command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C",
                       "target-cpu=native", str(sources / source)]
        modes = set()
        for alias, mode, target in aliases:
            command += ["--extern", f"{alias}={library(mode,target)}"]
            modes.add(mode)
        directories = sorted({str(Path(item["frozen"]).parent) for mode in modes for item in manifests[mode]["libraries"]})
        for directory in directories:
            command += ["-L", f"dependency={directory}"]
        executable = out / name
        command += ["-o", str(executable)]
        commands.append(command)
        with (out / f"{name}-build.log").open("w") as log:
            subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=True)
        return executable

    def run(name, executable, arguments):
        command = [str(executable), *map(str,arguments)]
        with (out / f"{name}-run.log").open("w") as log:
            subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=True,
                           env={**os.environ,"RAYON_NUM_THREADS":"4"}, preexec_fn=bounded)
        runs.append({"name":name,"command":command,"executable_sha256":sha(executable)})

    aliases = [("rcs","reference","rcs"),("rcs_candidate","candidate","rcs"),
               ("serde_json","reference","serde_json"),("parallel","reference","experimental_parallel")]
    check = build("exact-check", "witness_generation_check.rs", aliases)
    run("exact-check",check,[args.catalogue.resolve(),out / "exact-result"])

    # The existing complete fixture retains all generation/admission/history
    # checks. Paired runs use the same salt and alternate process order.
    executables = {}
    for mode in ["reference","candidate"]:
        aliases=[("rcs",mode,"rcs"),("serde_json",mode,"serde_json"),("parallel",mode,"experimental_parallel")]
        executables[mode]=build(f"{mode}-trace","evm_loop.rs",aliases)
    samples=[]
    for round in range(5):
        order=["reference","candidate"] if round%2==0 else ["candidate","reference"]
        pair={}
        for position,mode in enumerate(order):
            destination=out/f"round-{round}-{mode}"
            run(f"round-{round}-{mode}",executables[mode],
                [args.catalogue.resolve(),destination,4096,101+round,"direct","trace-only"])
            record=json.loads((destination/"report.json").read_text())
            pair[mode]=record
            samples.append({"round":round,"warmup":round==0,"position":position,
                "mode":mode,"salt":101+round,"witness_generation_ms":record["witness_generation_ms"]})
        for field in ["scope","iterations","salt","mode","opcode_visits","gas_used","opcode_counts",
                      "final_result_little_endian_limbs","bytecode_hex","component_inventory",
                      "source_count","live_components","initial_boundary_tuples","final_boundary_tuples"]:
            assert pair["reference"][field]==pair["candidate"][field],field
    summary={}
    for mode in ["reference","candidate"]:
        measured=[entry["witness_generation_ms"] for entry in samples if entry["mode"]==mode and not entry["warmup"]]
        summary[mode]={"median_ms":statistics.median(measured),"min_ms":min(measured),"max_ms":max(measured),"samples_ms":measured}
    summary["median_speedup"]=summary["reference"]["median_ms"]/summary["candidate"]["median_ms"]

    # Same public-API decomposition as the retained baseline; this is a
    # diagnostic of overlapping replays/scans, not an additive phase model.
    profile=build("candidate-profile","witness_generation_profile.rs",
        [("rcs","candidate","rcs"),("serde_json","candidate","serde_json"),
         ("parallel","candidate","experimental_parallel"),("primitives","candidate","experimental_primitives")])
    run("candidate-profile",profile,[args.catalogue.resolve(),out/"candidate-profile-result",4096])
    manifest={"scope":"Exact host-generation correctness and paired generation-only latency; no prover performance comparison",
        "source_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=sources,text=True).strip(),
        "reference_runtime_manifest":str(args.reference_manifest.resolve()),"reference_runtime_manifest_sha256":sha(args.reference_manifest),
        "candidate_runtime_manifest":str(args.candidate_manifest.resolve()),"candidate_runtime_manifest_sha256":sha(args.candidate_manifest),
        "catalogue":str(args.catalogue.resolve()),"catalogue_sha256":sha(args.catalogue),
        "commands":commands,"runs":runs,"samples":samples,"summary":summary,
        "exact_report":json.loads((out/"exact-result/report.json").read_text()),
        "proof_sha256":{str(path.relative_to(out)):sha(path) for path in out.glob("exact-result/*.proof")},
        "source_sha256":{str(sources/file):sha(sources/file) for file in ["witness_generation_check.rs","witness_generation_profile.rs","evm_loop.rs","evm_loop_trace.rs",Path(__file__).name]}}
    (out/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
