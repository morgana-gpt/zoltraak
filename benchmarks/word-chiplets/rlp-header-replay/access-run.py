#!/usr/bin/env python3
"""Replay actual access-list structure/counts and counted header receipts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUNTIME_SOURCE = "99ec1fc18c860e350a992952f55d17d413d8bca1"
SOURCE_SHA = "cb1586cd27426c455b8b17e2d5f139b350d5af3b30a79cdd56622983d468b108"
FIXTURE_SHA = "7857da0bfec1e09406152bc016884fc6495fbcf5c04ed57197379e9331525cde"
MODULES = ["WordDsl", "WordDsl/StackStep", "WordDsl/WordWindow", "WordDsl/BytePrefix",
           "WordDsl/ImmutableInputDeclarations", "WordDsl/RlpHeader", "WordDsl/Type2Header",
           "WordDsl/TransactionHeader", "WordDsl/InputByteCount", "WordDsl/HeaderCountedData",
           "WordDsl/Type2CountedData", "WordDsl/InputUInt64", "WordDsl/Type2NonceGas", "WordDsl/InputUInt256", "WordDsl/Type2FeeValue", "WordDsl/Type2AccessList", "WordDsl/Type2AccessCounted"]
ACCESS_SHA = "a1ce8fd02e736e07ef7c64c2f9a8893a4e73bede0299a818356088f6b72ad813"
FEE_FIXTURE = HERE.parent / "tx-header-replay/mainnet-18884864-tx0.json"
FEE_SHA = "1964171aab9c67b5cffbb11a8dbaf6da2421f15ffe8c8909c65d2eb6fecde464"


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def checked(path, expected):
    actual = digest(path)
    if actual != expected:
        raise ValueError(f"SHA256 mismatch for {path}: {actual} != {expected}")


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--sources", type=Path, help="Use an existing export after checking its exact hash")
    parser.add_argument("--mode", choices=("smoke", "proof"), default="proof")
    args = parser.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("Generated witnesses/proofs must stay outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    environment["RAYON_NUM_THREADS"] = "4"
    if args.sources is None:
        lean_root = ROOT / "ZoltraakEVM"
        for module in MODULES:
            target = lean_root / ".lake/build/lib/lean/ZkEvm" / f"{module}.olean"
            target.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["lake", "env", "lean", "-o", str(target), f"ZkEvm/{module}.lean"],
                           cwd=lean_root, check=True, preexec_fn=cap(), env=environment)
        sources = output / "sources.json"
        with sources.open("w") as file:
            subprocess.run(["lake", "env", "lean", "--run", str(HERE / "export-access-header.lean")],
                           cwd=lean_root, stdout=file, check=True, preexec_fn=cap(), env=environment)
    else:
        sources = args.sources.resolve()
    checked(sources, SOURCE_SHA)
    fixtures = output / "rlp-fixtures.json"
    subprocess.run(["python3", str(HERE / "make-fixtures.py"), "--output", str(fixtures)],
                   check=True, preexec_fn=cap(), env=environment)
    checked(fixtures, FIXTURE_SHA)
    access_fixtures = output / "access-fixtures.json"
    subprocess.run(["python3", str(HERE / "make-access-fixtures.py"), "--output", str(access_fixtures)],
                   check=True, preexec_fn=cap(), env=environment)
    checked(access_fixtures, ACCESS_SHA)
    checked(FEE_FIXTURE, FEE_SHA)
    fee = json.loads(FEE_FIXTURE.read_text())[0]
    raw = json.loads(fixtures.read_text())["positives"][0]["raw"]
    if fee["provenance"]["raw_signed_transaction"] != "0x" + raw:
        raise ValueError("Fee and RLP fixtures refer to different original signed bytes")
    manifest = json.loads(args.runtime_manifest.read_text())
    if manifest["compiled_source_commit"] != RUNTIME_SOURCE:
        raise ValueError("Runtime is not the reviewed frozen T2 source")
    libraries = {}
    for library in manifest["libraries"]:
        checked(library["frozen"], library["sha256"])
        target = library["target"]
        if target in {"rcs", "serde_json", "experimental_parallel"}:
            if target in libraries:
                raise ValueError(f"Ambiguous selected runtime target: {target}")
            libraries[target] = Path(library["frozen"])
    executable = output / "replay"
    command = ["rustc", "--edition=2024", "-O", str(HERE / "access-replay.rs"), "-o", str(executable),
               "-L", f"dependency={libraries['rcs'].parent}"]
    for name, target in [("rcs", "rcs"), ("serde_json", "serde_json"), ("parallel", "experimental_parallel")]:
        command += ["--extern", f"{name}={libraries[target]}"]
    subprocess.run(command, check=True, preexec_fn=cap(), env=environment)
    with (output / "replay.log").open("w") as file:
        subprocess.run([str(executable), str(sources), str(fixtures), str(access_fixtures), str(FEE_FIXTURE), str(output), args.mode],
                       check=True, stdout=file, preexec_fn=cap(), env=environment)
    paths = [HERE / name for name in ("make-fixtures.py", "make-access-fixtures.py", "replay.rs", "counted-replay.rs", "access-trace.rs", "access-replay.rs", "access-run.py", "export-access-header.lean")]
    paths += [ROOT / "ZoltraakEVM/ZkEvm" / f"{module}.lean" for module in MODULES]
    record = dict(runtime_source=RUNTIME_SOURCE, runtime_manifest_sha256=digest(args.runtime_manifest),
                  sources_sha256=digest(sources), fixtures_sha256=digest(fixtures), access_fixture_sha256=digest(access_fixtures), fee_fixture_sha256=digest(FEE_FIXTURE),
                  source_file_sha256={str(path.relative_to(ROOT)): digest(path) for path in paths},
                  report_sha256=digest(output / "report.json"), mode=args.mode,
                  native_workers=4, rayon_workers=4, address_space_cap_bytes=24 << 30)
    (output / "replay-manifest.json").write_text(json.dumps(record, indent=2) + "\n")


if __name__ == "__main__":
    main()
