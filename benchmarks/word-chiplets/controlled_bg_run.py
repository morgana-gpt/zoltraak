#!/usr/bin/env python3
"""Run the controlled B/G cross against frozen native 74, without a backend rebuild."""
import argparse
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
ALIASES = {
    "rcs": "rcs",
    "parallel": "experimental_parallel",
    "rayon": "rayon",
    "serde_json": "serde_json",
    "tracing": "tracing",
    "leanvm_verifier": "verifier",
    "serde": "serde",
}


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(_signal, _frame):
    raise KeyboardInterrupt


def run_attached(command, log, environment):
    child = subprocess.Popen(
        command, stdout=log, stderr=subprocess.STDOUT,
        env=environment, preexec_fn=cap,
    )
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


def write_manifest(output, manifest):
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--config", type=Path, default=HERE / "controlled_bg_config.json")
    parser.add_argument("--cell", choices=("all", "0", "1", "2", "3", "4"), default="all")
    args = parser.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("Proof data must remain outside the checkout")
    output.mkdir(parents=True, exist_ok=False)
    config = json.loads(args.config.read_text())
    original = json.loads(args.runtime_manifest.read_text())
    if original.get("compiled_source_commit", original.get("source_commit")) != PINNED:
        raise ValueError("Expected the reviewed frozen native 74 runtime")
    compiler = original["compiler_environment"]
    if "target-cpu=native" not in compiler["EVM_PROOF_CARGO_ENCODED_RUSTFLAGS"]:
        raise ValueError("Runtime lacks the accepted native compiler flags")
    if "pclmulqdq" not in compiler["EVM_PROOF_CARGO_CFG_TARGET_FEATURE"].split(","):
        raise ValueError("Runtime lacks the measured native field implementation")
    if original.get("allocator") != "System" or original.get("workers") != {"native": 4, "rayon": 4}:
        raise ValueError("Expected the matching System allocator and four plus four workers")
    if len(original["libraries"]) != 92:
        raise ValueError("Expected the complete frozen 92-library set")
    libraries = {}
    for record in original["libraries"]:
        if digest(record["frozen"]) != record["sha256"]:
            raise ValueError(f"Frozen library changed: {record['target']}")
        if record["target"] in ALIASES.values():
            if record["target"] in libraries:
                raise ValueError("Ambiguous selected library")
            libraries[record["target"]] = Path(record["frozen"])
    if set(libraries) != set(ALIASES.values()):
        raise ValueError("Missing required frozen libraries")
    if any(path.parent != libraries["rcs"].parent for path in libraries.values()):
        raise ValueError("Expected one frozen dependency search directory")
    executable = output / "controlled-bg"
    command = [
        "rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native",
        str(HERE / "controlled_bg.rs"),
        "-L", f"dependency={libraries['rcs'].parent}", "-o", str(executable),
    ]
    for alias, target in ALIASES.items():
        command += ["--extern", f"{alias}={libraries[target]}"]
    environment = dict(os.environ, RAYON_NUM_THREADS="4")
    source_paths = [
        HERE / "controlled_bg.rs", HERE / "controlled_bg_run.py",
        HERE.parent / "common-layer-profile/support/profile.rs",
    ]
    manifest = dict(
        scope=__doc__, runtime_source_commit=PINNED,
        runtime_manifest_sha256=digest(args.runtime_manifest),
        runtime_manifest_path=str(args.runtime_manifest.resolve()),
        driver_source_commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True,
        ).strip(),
        source_sha256={str(path.relative_to(ROOT)): digest(path) for path in source_paths},
        config=config, config_sha256=digest(args.config), config_source=str(args.config.resolve()),
        compile=command, compiler_environment=compiler, native_workers=4, rayon_workers=4,
        allocator="System", address_space_cap_bytes=24 << 30,
        no_backend_rebuild=True, selected_cell=args.cell,
        cell_processes="separate attached child per cell; one warmup plus configured fresh salts",
        measurements="unsubscribed full proofs; separate exact traced diagnostic per cell",
        cells=[],
    )
    write_manifest(output, manifest)
    with (output / "build.log").open("w") as log:
        status, usage = run_attached(command, log, environment)
    manifest.update(build_returncode=status, build_peak_rss_kib=usage.ru_maxrss)
    write_manifest(output, manifest)
    if status:
        raise RuntimeError((output / "build.log").read_text())
    manifest["executable_sha256"] = digest(executable)
    cells = range(5) if args.cell == "all" else [int(args.cell)]
    for cell in cells:
        directory = output / f"process-cell-{cell}"
        directory.mkdir()
        invocation = [str(executable), str(args.config.resolve()), str(directory / "result"), str(cell)]
        started = time.monotonic()
        with (directory / "run.log").open("w") as log:
            status, usage = run_attached(invocation, log, environment)
        record = dict(
            cell=cell, command=invocation, returncode=status,
            whole_process_wall_seconds=time.monotonic() - started, peak_rss_kib=usage.ru_maxrss,
            result_sha256={
                str(path.relative_to(directory)): digest(path)
                for path in (directory / "result").rglob("*") if path.is_file()
            },
        )
        manifest["cells"].append(record)
        write_manifest(output, manifest)
        if status:
            raise RuntimeError((directory / "run.log").read_text())
    manifest["completed"] = True
    write_manifest(output, manifest)
    print(json.dumps({"output": str(output), "completed_cells": len(manifest["cells"])}))


if __name__ == "__main__":
    main()
