#!/usr/bin/env python3
"""Freeze the audited runtime, compile a shift driver, then run serially."""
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
    with open(path, "rb") as source:
        for block in iter(lambda: source.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--runtime-manifest", type=Path, required=True,
                        help="load_run.py manifest with exact frozen native libraries")
    parser.add_argument("--counts", default="1,3,63,64,65,4096,65536")
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--workers", type=int, default=4)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    runtime = out / "runtime"
    runtime.mkdir()
    source_manifest = json.loads(args.runtime_manifest.read_text())
    records = []
    for entry in source_manifest["libraries"]:
        source = Path(entry["frozen_path"])
        if sha(source) != entry["sha256"]:
            raise ValueError(f"runtime library hash mismatch: {source}")
        target = runtime / source.name
        shutil.copy2(source, target)
        records.append({"source_path": str(source), "frozen_path": str(target),
                        "sha256": sha(target), "bytes": target.stat().st_size})
    aliases = {"rcs": "rcs", "parallel": "experimental_parallel", "serde_json": "serde_json",
               "rayon": "rayon", "leanvm_verifier": "verifier"}
    executable = runtime / "word-shift-compare"
    driver = root / "benchmarks/word-chiplets/shift_compare.rs"
    command = ["rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "target-cpu=native", str(driver)]
    for alias, name in aliases.items():
        paths = list(runtime.glob(f"lib{name}-*.rlib"))
        if len(paths) != 1:
            raise ValueError(f"ambiguous or missing dependency: {name}")
        command += ["--extern", f"{alias}={paths[0]}"]
    command += ["-L", f"dependency={runtime}", "-o", str(executable)]
    source_commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    runtime_commit = source_manifest["rcs_source_commit"]
    env = os.environ | {"BENCHMARK_DRIVER_COMMIT": source_commit, "BENCHMARK_LIBRARY_COMMIT": runtime_commit,
                        "RAYON_NUM_THREADS": str(args.workers)}
    manifest = {"scope": "complete WordProgram Shift64 versus mask hybrid; no EVM or production witness-generation claim",
                "driver_source_commit": source_commit, "driver_sha256": sha(driver), "rcs_source_commit": runtime_commit,
                "input_manifest": str(args.runtime_manifest.resolve()), "input_manifest_sha256": sha(args.runtime_manifest),
                "build_command": command, "libraries": records, "allocator": "system", "workers": args.workers,
                "address_space_limit_bytes": 24 << 30,
                "rustc": subprocess.check_output(["rustc", "--version", "--verbose"], text=True),
                "cpu": subprocess.check_output(["lscpu"], text=True), "runs": [],
                "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}

    def save():
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")

    save()
    with (out / "build.log").open("w") as log:
        result = subprocess.run(command, stdout=log, stderr=log, env=env)
    if result.returncode:
        raise RuntimeError("driver build failed; retained build.log")
    manifest["executable_sha256"] = sha(executable)
    save()

    def cap():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))

    for name, counts, repeats, warmups in [("smoke", "64", 1, 0), ("measured", args.counts, args.repeats, 1)]:
        available = int(next(line.split()[1] for line in Path("/proc/meminfo").read_text().splitlines()
                             if line.startswith("MemAvailable:"))) * 1024
        if available < 32 << 30:
            raise RuntimeError("less than 32 GiB available before run")
        command = [str(executable), str(out / name), "--counts", counts, "--workers", str(args.workers),
                   "--repeats", str(repeats), "--warmups", str(warmups)]
        started = time.monotonic()
        with (out / f"{name}.log").open("w") as log:
            result = subprocess.run(command, stdout=log, stderr=log, env=env, preexec_fn=cap)
        record = {"name": name, "args": command, "returncode": result.returncode,
                  "wall_seconds": time.monotonic() - started, "available_bytes_before": available}
        manifest["runs"].append(record)
        save()
        print(json.dumps(record), flush=True)
        if result.returncode:
            raise RuntimeError(f"{name} failed; retained log")
        subprocess.run(["python3", str(root / "benchmarks/word-chiplets/summarize_shift.py"),
                        str(out / name / "report.json")], check=True)
    manifest["finished_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    save()


if __name__ == "__main__":
    main()
