#!/usr/bin/env python3
"""Freeze exactly the libraries reported by one successful Cargo JSON build.

Example: parallel_freeze.py BUILD.jsonl SOURCE_ROOT FRESH_OUTPUT
  --source-commit FULL_BASE_SHA --rustflags='-C target-cpu=native'
  --cargo-manifest tools/evm-message-proof/Cargo.toml
  --cargo-command-json '["cargo","build","--release","--message-format=json"]'
This records caller-supplied build flags; it cannot recover missing build facts.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cargo_json", type=Path)
    parser.add_argument("source_root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--source-commit", help="explicit base SHA, required for non-Git source archives")
    parser.add_argument("--rustflags", required=True, help="actual build flags; use --rustflags=VALUE")
    parser.add_argument("--rustc", default="rustc", help="compiler used for this build")
    parser.add_argument("--rustc-version", help="override with recorded build compiler version")
    parser.add_argument("--cargo-manifest", type=Path, required=True)
    parser.add_argument("--cargo-command-json", required=True, help="actual Cargo argument vector as a JSON array")
    args = parser.parse_args()
    source, output, cargo_json = args.source_root.resolve(), args.output.resolve(), args.cargo_json.resolve()
    command = json.loads(args.cargo_command_json)
    if not isinstance(command, list) or not command or not all(isinstance(arg, str) for arg in command):
        parser.error("cargo-command-json must be a nonempty array of strings")
    cargo_manifest = args.cargo_manifest
    if not cargo_manifest.is_absolute():
        cargo_manifest = source / cargo_manifest
    cargo_manifest = cargo_manifest.resolve(strict=True)
    git = subprocess.run(["git", "rev-parse", "--show-toplevel"], cwd=source, text=True, capture_output=True)
    is_git = git.returncode == 0 and Path(git.stdout.strip()).resolve() == source
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip() if is_git else None
    base = args.source_commit or head
    if not base:
        parser.error("source archive requires --source-commit")
    patch = subprocess.check_output(["git", "diff", "--binary", "HEAD", "--"], cwd=source, text=True) if is_git else None
    files = []
    excluded = {".git", ".local", "target", "node_modules", "__pycache__"}
    for directory, children, names in os.walk(source):
        children[:] = sorted(name for name in children if name not in excluded)
        files += [Path(directory) / name for name in sorted(names)
                  if Path(name).suffix in {".rs", ".toml"} or name == "Cargo.lock"]
    source_hashes = {str(path.relative_to(source)): sha(path) for path in files}
    messages = []
    for line in cargo_json.read_text().splitlines():
        try:
            messages.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    if not any(m.get("reason") == "build-finished" and m.get("success") for m in messages):
        parser.error("Cargo output has no successful build-finished message")
    output.mkdir(parents=True, exist_ok=False)
    (output / "runtime").mkdir()
    records, seen = [], set()
    for message in messages:
        if message.get("reason") != "compiler-artifact":
            continue
        for filename in message["filenames"]:
            path = Path(filename)
            if not (path.suffix == ".rlib" or
                ("proc-macro" in message["target"]["kind"] and path.suffix in {".so", ".dylib", ".dll"})):
                continue
            path = (path if path.is_absolute() else source / path).resolve(strict=True)
            if path in seen:
                continue
            seen.add(path)
            destination = output / "runtime" / path.name
            digest = sha(path)
            if destination.exists() and sha(destination) != digest:
                raise RuntimeError(f"different artifacts share filename {path.name}")
            shutil.copy2(path, destination)
            if sha(destination) != digest:
                raise RuntimeError(f"artifact changed while freezing: {path}")
            records.append(dict(target=message["target"]["name"], package_id=message["package_id"],
                kind=message["target"]["kind"], features=message["features"], source=str(path),
                frozen=str(destination), sha256=digest, bytes=destination.stat().st_size))
    if not any(record["target"] == "rcs" for record in records):
        raise RuntimeError("Cargo artifact stream contains no RCS library")
    manifest = dict(compiled_source_commit=base, source_git_head=head, source_root=str(source),
        working_tree_patch=patch, source_sha256=source_hashes,
        source_hash_scope="Rust, TOML and Cargo.lock files; excludes .git/.local/target/node_modules/__pycache__",
        rustc=args.rustc_version or subprocess.check_output([args.rustc, "--version", "--verbose"], text=True).strip(),
        rustflags=args.rustflags, rustflags_provenance="explicit caller-supplied actual build flags",
        cargo_manifest=str(cargo_manifest), cargo_manifest_sha256=sha(cargo_manifest), cargo_command=command,
        cargo_json=str(cargo_json), cargo_json_sha256=sha(cargo_json), libraries=records)
    (output / "runtime-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"Frozen {len(records)} Cargo-reported libraries in {output}")


if __name__ == "__main__":
    main()
