#!/usr/bin/env python3
"""Rebuild and prove the pure full-width fee-affordability/debit consumer."""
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
SOURCE_SHA = "e6dcb6a05e08f2802dfa04852493565c2bce95df32c57508cba88f36cf67a447"
FIXTURE_SHA = "fd768241cf0869f39560b0be48637902f3ed367302938e56f10f629370cf6b8b"
PRIOR_SOURCE_SHA = "ee0862e142e956d8276c928a5042901f9ab8a1fc3c88b6c9b91ad5a38b0bed2e"
MODULES = ["WordDsl", "WordDsl/StackStep", "WordDsl/WordWindow", "WordDsl/BytePrefix",
           "WordDsl/ImmutableInputDeclarations", "WordDsl/RlpHeader", "WordDsl/Type2Header",
           "WordDsl/TransactionHeader", "WordDsl/InputByteCount", "WordDsl/HeaderCountedData",
           "WordDsl/Type2CountedData", "WordDsl/InputUInt64", "WordDsl/Type2NonceGas",
           "WordDsl/InputUInt256", "WordDsl/Type2FeeValue", "WordDsl/Type2AccessList",
           "WordDsl/Type2AccessCounted", "WordDsl/GasPriceProduct", "WordDsl/FeeAffordability"]


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def checked(path, expected):
    actual = digest(path)
    if expected is None or actual != expected:
        raise ValueError(f"SHA256 mismatch for {path}: {actual} != {expected}")


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--sources", type=Path, help="Reuse an export after checking its exact hash")
    parser.add_argument("--mode", choices=("smoke", "proof"), default="proof")
    args = parser.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("Generated witnesses/proofs must stay outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    environment["RAYON_NUM_THREADS"] = "4"
    lean_root = ROOT / "ZoltraakEVM"
    if args.sources is None:
        for module in MODULES:
            target = lean_root / ".lake/build/lib/lean/ZkEvm" / f"{module}.olean"
            target.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["lake", "env", "lean", "-o", str(target), f"ZkEvm/{module}.lean"],
                           cwd=lean_root, check=True, preexec_fn=cap(), env=environment)
        sources = output / "sources.json"
        with sources.open("w") as file:
            subprocess.run(["lake", "env", "lean", "--run", str(HERE / "export-fee-affordability.lean")],
                           cwd=lean_root, stdout=file, check=True, preexec_fn=cap(), env=environment)
        prior = output / "prior-sources.json"
        with prior.open("w") as file:
            subprocess.run(["lake", "env", "lean", "--run", str(HERE / "export-gas-product.lean")],
                           cwd=lean_root, stdout=file, check=True, preexec_fn=cap(), env=environment)
        checked(prior, PRIOR_SOURCE_SHA)
        assert json.loads(prior.read_text()) == json.loads(sources.read_text())[:43]
    else:
        sources = args.sources.resolve()
    checked(sources, SOURCE_SHA)
    fixtures = output / "affordability-fixtures.json"
    subprocess.run(["python3", str(HERE / "make-affordability-fixtures.py"), "--output", str(fixtures)],
                   check=True, preexec_fn=cap(), env=environment)
    checked(fixtures, FIXTURE_SHA)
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
    command = ["rustc", "--edition=2024", "-O", str(HERE / "affordability-replay.rs"), "-o", str(executable),
               "-L", f"dependency={libraries['rcs'].parent}"]
    for name, target in [("rcs", "rcs"), ("serde_json", "serde_json"), ("parallel", "experimental_parallel")]:
        command += ["--extern", f"{name}={libraries[target]}"]
    subprocess.run(command, check=True, preexec_fn=cap(), env=environment)
    with (output / "replay.log").open("w") as file:
        subprocess.run([str(executable), str(sources), str(fixtures), str(output), args.mode],
                       check=True, stdout=file, preexec_fn=cap(), env=environment)
    paths = [HERE / name for name in ("make-affordability-fixtures.py", "affordability-replay.rs",
                                      "affordability-run.py", "export-fee-affordability.lean", "export-gas-product.lean")]
    paths += [ROOT / "ZoltraakEVM/ZkEvm" / f"{module}.lean" for module in MODULES]
    record = dict(runtime_source=RUNTIME_SOURCE, runtime_manifest_sha256=digest(args.runtime_manifest),
                  sources_sha256=digest(sources), fixtures_sha256=digest(fixtures),
                  source_file_sha256={str(path.relative_to(ROOT)): digest(path) for path in paths},
                  report_sha256=digest(output / "report.json"), mode=args.mode,
                  native_workers=4, rayon_workers=4, address_space_cap_bytes=24 << 30)
    (output / "replay-manifest.json").write_text(json.dumps(record, indent=2) + "\n")


if __name__ == "__main__":
    main()
