#!/usr/bin/env python3
"""Actual 897-definition old-Rs64 producer cost probe; deliberately rejecting frames."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PINNED = "74f7da4fa67f2c29d69c0b5fbdc71f8851c16675"


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(_signal, _frame):
    raise KeyboardInterrupt


def run_attached(command, log, environment):
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT, env=environment, preexec_fn=cap)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return child.returncode, usage
    except BaseException:
        old_term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        old_int = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
            else:
                child.wait()
        finally:
            signal.signal(signal.SIGTERM, old_term)
            signal.signal(signal.SIGINT, old_int)
        raise


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--mode", choices=("geometry", "smoke", "pilot"), default="smoke")
    parser.add_argument("--source",type=Path,required=True)
    parser.add_argument("--inventory",type=Path,required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("Proof data must remain outside the checkout")
    output.mkdir(parents=True, exist_ok=False)
    if args.source.stat().st_size != 440311883 or digest(args.source) != "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd":
        raise ValueError("Expected the maintained journal-frontier 855-Lean/897-compiled export")
    if digest(args.inventory) != "591581b2915cffa6341c4be2c547fb3a28ed8fa6dd300e1c706cf7ec574302ee":
        raise ValueError("Expected the exact reviewed compiled-costs.csv")
    with args.inventory.open() as file:
        records = list(csv.DictReader(file))
    if len(records) != 897:
        raise ValueError("Expected all 897 inventory records")
    with (ROOT/"IRs/Concrete-components.csv").open() as file:
        reviews = list(csv.DictReader(file))
    if len(reviews) != 897 or any(a['id'] != b['id'] or a['name'] != b['name'] for a,b in zip(records,reviews)):
        raise ValueError("Source review-status directory differs from pinned IDs/names")
    expected = [{**{key: value if key == "name" else int(value) for key,value in row.items()},
                 "review_status": review["review_status"]} for row,review in zip(records,reviews)]
    if sum(row['review_status'].startswith('unused') for row in expected) != 69:
        raise ValueError("Expected all 69 unused helpers, without omission")
    (output/"expected-inventory.json").write_text(json.dumps(expected)+"\n")
    original = json.loads(args.runtime_manifest.read_text())
    if original.get("compiled_source_commit", original.get("source_commit")) != PINNED:
        raise ValueError("Expected the reviewed native conditional-local runtime")
    libraries = {}
    for record in original["libraries"]:
        if digest(record["frozen"]) != record["sha256"]:
            raise ValueError(f"Frozen library changed: {record['target']}")
        if record["target"] in {"rcs", "experimental_parallel", "experimental_primitives", "rayon", "serde_json", "tracing", "verifier", "serde", "zoltraak_witness_runtime"}:
            if record["target"] in libraries:
                raise ValueError("Ambiguous selected library")
            libraries[record["target"]] = Path(record["frozen"])
    executable = output / "pilot"
    command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native",
               str(HERE / "original_evm_cold_once.rs"), "-L", f"dependency={libraries['rcs'].parent}", "-o", str(executable)]
    for alias, target in [("rcs", "rcs"), ("parallel", "experimental_parallel"), ("primitives", "experimental_primitives"),
                          ("rayon", "rayon"), ("serde_json", "serde_json"), ("tracing", "tracing"), ("leanvm_verifier", "verifier"), ("serde", "serde"), ("witness_runtime", "zoltraak_witness_runtime")]:
        command += ["--extern", f"{alias}={libraries[target]}"]
    environment = dict(os.environ, RAYON_NUM_THREADS="4")
    manifest = dict(scope=__doc__, runtime_source_commit=PINNED,
                    runtime_manifest_sha256=digest(args.runtime_manifest), mode=args.mode,
                    driver_source_commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                    source_sha256={str(path.relative_to(ROOT)):digest(path) for path in [HERE/"original_evm_cold_once.rs",HERE/"original_evm_cold_once_run.py",ROOT/"IRs/Concrete-components.csv",HERE.parent/"common-layer-profile/support/profile.rs"]},
                    source_path=str(args.source),input_export_sha256=digest(args.source),inventory_path=str(args.inventory),inventory_sha256=digest(args.inventory),
                    compile=command, native_workers=4, rayon_workers=4, address_space_cap_bytes=24<<30,
                    no_backend_rebuild=True, no_N256_substitution=True)
    with (output/"build.log").open("w") as log:
        status, _ = run_attached(command, log, environment)
        if status:
            raise RuntimeError((output/"build.log").read_text())
    started=time.monotonic()
    with (output/"run.log").open("w") as log:
        status,usage=run_attached([str(executable),str(args.source),str(output/"expected-inventory.json"),str(output/"result"),args.mode], log, environment)
    manifest.update(returncode=status,wall_seconds=time.monotonic()-started,peak_rss_kib=usage.ru_maxrss,
                    executable_sha256=digest(executable),result_sha256={str(path.relative_to(output)):digest(path) for path in (output/"result").iterdir()})
    (output/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    if status:
        raise RuntimeError((output/"run.log").read_text())
    print(json.dumps({"output":str(output),"returncode":status,"wall_seconds":manifest["wall_seconds"]}))


if __name__ == "__main__":
    main()
