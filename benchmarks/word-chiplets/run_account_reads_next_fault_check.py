#!/usr/bin/env python3
"""Replay the completed-next-fault account-read/provider proof against frozen libraries.

This driver compiles no Lean modules or backend crate. It checks every library
hash from the accepted runtime manifest, aliases the actual Cargo library
targets, compiles the retained Rust fixture and runs its full-proof controls.
The Rust fixture names its persistent provider/terminal export paths explicitly.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--workdir", type=Path, default=Path.cwd())
    parser.add_argument(
        "--runtime-manifest",
        type=Path,
        default=Path(
            "/home/codex/work/evm-message-proof-artifacts/word-chiplets/"
            "combined-preallocation-v1/runtime-manifest.json"
        ),
    )
    parser.add_argument(
        "--clients",
        type=Path,
        default=Path(
            "/home/codex/work/evm-message-proof-artifacts/word-chiplets/"
            "account-reads-next-fault-v1/client-sources.json"
        ),
    )
    arguments = parser.parse_args()
    workdir = arguments.workdir.resolve()
    output = workdir / ".local"
    output.mkdir(parents=True, exist_ok=True)
    manifest = json.loads(arguments.runtime_manifest.read_text())
    libraries = manifest["libraries"]
    checks = []
    for library in libraries:
        path = Path(library["frozen"])
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        if digest != library["sha256"]:
            raise RuntimeError(f"Frozen library hash changed: {path}")
        checks.append({**library, "verified_sha256": digest})

    source = Path(__file__).with_name("account_reads_next_fault_check.rs").resolve()
    command = ["rustc", "--edition=2024", "-O", str(source)]
    for target, alias in [
        ("rcs", "rcs"),
        ("serde_json", "serde_json"),
        ("experimental_parallel", "parallel"),
    ]:
        matches = [library for library in libraries if library["target"] == target]
        if len(matches) != 1:
            raise RuntimeError(f"Expected one frozen target: {target}")
        command.extend(["--extern", f"{alias}={matches[0]['frozen']}"])
    executable = output / "check_account_reads_next_fault"
    command.extend(
        ["-L", f"dependency={Path(libraries[0]['frozen']).parent}", "-o", str(executable)]
    )
    (output / "account-reads-next-fault-build-command.json").write_text(
        json.dumps(command, indent=2) + "\n"
    )
    (output / "account-reads-next-fault-runtime-checks.json").write_text(
        json.dumps(checks, indent=2) + "\n"
    )
    with (output / "account-reads-next-fault-build.log").open("w") as log:
        subprocess.run(command, cwd=workdir, stdout=log, stderr=subprocess.STDOUT, check=True)
    with (output / "account-reads-next-fault-check.log").open("w") as log:
        subprocess.run(
            [str(executable), str(arguments.clients.resolve())],
            cwd=workdir,
            env={**os.environ, "RAYON_NUM_THREADS": "4"},
            stdout=log,
            stderr=subprocess.STDOUT,
            check=True,
        )
    print((output / "account-reads-next-fault-validation.json").read_text())


if __name__ == "__main__":
    main()
