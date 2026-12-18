#!/usr/bin/env python3
"""Freeze exact pre/post profiling runtimes and compare complete mock proofs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import time


def sha(path):
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        for block in iter(lambda: file.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--baseline-artifacts", type=Path, required=True)
    parser.add_argument("--profiled-artifacts", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    source = root / "benchmarks/word-chiplets/opening_profile.rs"
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    manifest = {"scope": "full canonical mock proofs, with final word sumcheck and PCS diagnostics",
                "driver_commit": commit, "driver_sha256": sha(source), "allocator": "system", "native_workers": 4,
                "rayon_workers": 4, "rounds": args.rounds, "warmups_per_case": 1,
                "address_space_limit_bytes": 24 << 30, "runtimes": {}, "runs": [],
                "rustc": subprocess.check_output(["rustc", "--version", "--verbose"], text=True),
                "cpu": subprocess.check_output(["lscpu"], text=True),
                "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}

    def save():
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")

    for name, artifact_dir in [("baseline", args.baseline_artifacts), ("profiled", args.profiled_artifacts)]:
        manifests = list(artifact_dir.glob("*manifest.json"))
        cargo_jsons = list(artifact_dir.glob("*build.jsonl"))
        if len(manifests) != 1 or len(cargo_jsons) != 1:
            raise ValueError("ambiguous artifact manifest or Cargo JSON")
        frozen = json.loads(manifests[0].read_text())
        artifacts = [json.loads(line) for line in cargo_jsons[0].read_text().splitlines() if line.startswith("{")]
        runtime = out / f"runtime-{name}"
        runtime.mkdir()
        libraries, records = {}, []
        for artifact in artifacts:
            if artifact.get("reason") != "compiler-artifact":
                continue
            for original in artifact["filenames"]:
                if not original.endswith((".rlib", ".so")):
                    continue
                path = Path(original)
                if artifact["target"]["name"] == "rcs":
                    entry = next(entry for entry in frozen["artifacts"] if entry["name"].endswith(".rlib"))
                    path = Path(entry["retained_path"])
                    if sha(path) != entry["sha256"]:
                        raise ValueError("frozen RCS library hash mismatch")
                target = runtime / path.name
                shutil.copy2(path, target)
                libraries[artifact["target"]["name"]] = target
                records.append({"original": original, "retained_path": str(target), "sha256": sha(target), "bytes": target.stat().st_size})
        executable = runtime / "opening-profile"
        command = ["rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "target-cpu=native", str(source)]
        for alias, crate in {"rcs": "rcs", "primitives": "experimental_primitives", "parallel": "experimental_parallel",
                             "serde_json": "serde_json", "rayon": "rayon", "tracing": "tracing"}.items():
            command += ["--extern", f"{alias}={libraries[crate]}"]
        command += ["-L", f"dependency={runtime}", "-o", str(executable)]
        env = os.environ | {"BENCHMARK_DRIVER_COMMIT": commit, "BENCHMARK_LIBRARY_COMMIT": frozen["source_commit"], "RAYON_NUM_THREADS": "4"}
        manifest["runtimes"][name] = {"source_commit": frozen["source_commit"], "artifact_manifest": str(manifests[0]),
            "artifact_manifest_sha256": sha(manifests[0]), "cargo_json_sha256": sha(cargo_jsons[0]),
            "libraries": records, "build_command": command}
        save()
        with (out / f"build-{name}.log").open("w") as log:
            result = subprocess.run(command, stdout=log, stderr=log, env=env)
        if result.returncode:
            raise RuntimeError(f"{name} driver compile failed; log retained")
        manifest["runtimes"][name]["executable_sha256"] = sha(executable)
        save()

    def cap():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))

    for name in ["baseline", "profiled"]:
        available = int(next(line.split()[1] for line in Path("/proc/meminfo").read_text().splitlines() if line.startswith("MemAvailable:"))) * 1024
        if available < 32 << 30:
            raise RuntimeError("less than 32 GiB available before run")
        command = [str(out / f"runtime-{name}/opening-profile"), str(out / name), str(args.rounds), str(int(name == "profiled"))]
        started = time.monotonic()
        with (out / f"run-{name}.log").open("w") as log:
            result = subprocess.run(command, stdout=log, stderr=log, env=os.environ | {"RAYON_NUM_THREADS": "4"}, preexec_fn=cap)
        entry = {"name": name, "command": command, "returncode": result.returncode, "wall_seconds": time.monotonic() - started,
                 "available_bytes_before": available}
        manifest["runs"].append(entry)
        save()
        print(json.dumps(entry), flush=True)
        if result.returncode:
            raise RuntimeError(f"{name} proof run failed; log retained")
    reports = {name: json.loads((out / name / "report.json").read_text()) for name in ["baseline", "profiled"]}
    samples = {name: {(row["phase"], row["fixture"], row["round"]): row for row in report["samples"]} for name, report in reports.items()}
    if samples["baseline"].keys() != samples["profiled"].keys():
        raise ValueError("sample sets differ")
    comparisons = []
    for key, before in samples["baseline"].items():
        after = samples["profiled"][key]
        if any(before[field] != after[field] for field in ["input_checksum_noncryptographic", "primary_words", "family_totals"]):
            raise ValueError("input or shape changed")
        left, right = sha(before["proof_file"]), sha(after["proof_file"])
        comparisons.append({"phase": key[0], "fixture": key[1], "round": key[2], "baseline_sha256": left,
                            "profiled_sha256": right, "identical": left == right})
    (out / "proof-comparison.json").write_text(json.dumps(comparisons, indent=2) + "\n")
    if not all(row["identical"] for row in comparisons):
        raise ValueError("profiling changed proof bytes")
    manifest["identical_proof_streams"] = len(comparisons)
    manifest["finished_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    save()
    print(json.dumps({"identical_proof_streams": len(comparisons), "manifest": str(out / "manifest.json")}), flush=True)


if __name__ == "__main__":
    main()
