#!/usr/bin/env python3
"""Freeze actual Cargo artifacts and run the homogeneous full-proof/kernel profile."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("out", type=Path)
parser.add_argument("--cargo-json", required=True, type=Path)
parser.add_argument("--retained-canonical-proofs", required=True, type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
out = args.out.resolve()
out.mkdir(exist_ok=False)
runtime = out / "runtime"
runtime.mkdir()


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


libraries = {}
records = []
for line in args.cargo_json.read_text().splitlines():
    artifact = json.loads(line)
    if artifact.get("reason") != "compiler-artifact":
        continue
    for filename in artifact["filenames"]:
        if not filename.endswith((".rlib", ".so")):
            continue
        original = Path(filename)
        copied = runtime / original.name
        shutil.copy2(original, copied)
        libraries[artifact["target"]["name"]] = copied
        records.append({"package_id": artifact["package_id"],
                        "target": artifact["target"]["name"], "original": filename,
                        "frozen": str(copied), "sha256": sha(copied),
                        "bytes": copied.stat().st_size})
shutil.copy2(args.cargo_json, out / "cargo-artifacts.jsonl")
source = root / "benchmarks/word-chiplets/homogeneous_profile.rs"
cmd = ["rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "target-cpu=native", str(source)]
for alias, name in [("rcs", "rcs"), ("parallel", "experimental_parallel"),
                    ("serde_json", "serde_json"), ("rayon", "rayon"),
                    ("leanvm_verifier", "verifier"), ("primitives", "experimental_primitives"),
                    ("tracing", "tracing"), ("pcs", "experimental_pcs")]:
    cmd.extend(["--extern", f"{alias}={libraries[name]}"])
cmd.extend(["-L", f"dependency={runtime}", "-o", str(out / "comparison")])
manifest = {"scope": "complete homogeneous Add proofs and separate standalone kernels plus trace diagnostics",
            "source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
            "cargo_json_sha256": sha(args.cargo_json), "libraries": records,
            "driver_sha256": sha(source), "fixture_sha256": sha(source.with_name("opening_profile.rs")),
            "addition_fixture_sha256": sha(source.with_name("old_new_add.rs")),
            "compile": cmd, "environment": {"RAYON_NUM_THREADS": "4"}, "allocator": "system",
            "address_space_limit_bytes": 24 << 30}
result = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
(out / "build.log").write_text(result.stdout)
manifest["compile_returncode"] = result.returncode
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
if result.returncode:
    raise SystemExit(result.stdout)
environment = os.environ.copy()
environment["RAYON_NUM_THREADS"] = "4"
manifest["run"] = [str(out / "comparison"), str(out / "result"), str(args.retained_canonical_proofs.resolve())]
manifest["started_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
started = time.monotonic()
with (out / "run.log").open("w") as log:
    def limit():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
    result = subprocess.run(manifest["run"], env=environment, stdout=log, stderr=subprocess.STDOUT,
                            preexec_fn=limit)
manifest["wall_seconds"] = time.monotonic() - started
manifest["finished_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
manifest["returncode"] = result.returncode
manifest["child_peak_rss_kib"] = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
manifest["executable_sha256"] = sha(out / "comparison")
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
print(json.dumps({key: manifest[key] for key in ["returncode", "wall_seconds", "child_peak_rss_kib"]}))
raise SystemExit(result.returncode)
