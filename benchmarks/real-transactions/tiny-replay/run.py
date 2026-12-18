#!/usr/bin/env python3
"""Bounded replay from Git sources and a separately supplied hash-checked runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess

HERE = Path(__file__).resolve().parent
VECTOR = HERE.parent / "vectors" / "scroll-5224657-tx1.json"
VECTOR_SHA = "ccc86a7ac38309c208efb2ff8b1b20506b3187829d280803dd135f5afe75f76a"
CATALOGUE_SHA = "feb634219afc41b02619c0b723b71331cd81c51e2f953d0a96fbe5819d846f3f"
RUNTIME_SOURCE = "99ec1fc18c860e350a992952f55d17d413d8bca1"
NAMES = {
    "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_0",
    "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_1",
    "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_2",
    "opcode_MSTORE_0x52_aligned_grow", "memory_grow",
    "opcode_family_ADDRESS_0x30__ORIGIN_0x32__CALLER_0x33__CALLVALUE_0x34__CALLDATASIZE_0x36__GASPRICE_0x3A__RETURNDATASIZE_0x3D__COINBASE_0x41__TIMESTAMP_0x42__NUMBER_0x43__PREVRANDAO_0x44__GASLIMIT_0x45__CHAINID_0x46__BASEFEE_0x48__BLOBBASEFEE_0x4A_variant_1",
    "opcode_LT_0x10_variant_1", "opcode_JUMPI_0x57_variant_1",
    "opcode_CALLDATALOAD_0x35_alignment_0", "opcode_SHR_0x1C_words_3",
    "opcode_JUMPDEST_0x5B_variant_1", "opcode_STOP_0x00_variant_1",
    "declare_scratch_anchor", "declare_scratch_1",
    "declare_immutable_input_anchor", "declare_immutable_input_1",
}


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def check(path, sha):
    actual = digest(path)
    if actual != sha:
        raise ValueError(f"SHA256 mismatch: {path}: {actual} != {sha}")


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", required=True, type=Path)
    parser.add_argument("--catalogue", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--mode", choices=("smoke", "proof"), default="proof")
    args = parser.parse_args()
    root = HERE.parents[2]
    output = args.output.resolve()
    if output == root or root in output.parents:
        raise ValueError("Generated artifacts must stay outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    check(VECTOR, VECTOR_SHA)
    check(args.catalogue, CATALOGUE_SHA)
    manifest = json.loads(args.runtime_manifest.read_text())
    if manifest["compiled_source_commit"] != RUNTIME_SOURCE:
        raise ValueError("This replay pins the reviewed T2 runtime source")
    libraries = {}
    for library in manifest["libraries"]:
        check(library["frozen"], library["sha256"])
        target = library["target"]
        if target not in {"rcs", "serde_json", "experimental_parallel"}:
            continue
        if target in libraries:
            raise ValueError(f"ambiguous target in runtime manifest: {target}")
        libraries[target] = Path(library["frozen"])
    catalogue = json.loads(args.catalogue.read_text())
    selected = [source for source in catalogue if source["name"] in NAMES]
    if len(selected) != len(NAMES) or {x["name"] for x in selected} != NAMES:
        raise ValueError("Missing or duplicate canonical source family")
    selected_path = output / "canonical-sources.json"
    selected_path.write_text(json.dumps(selected, indent=2) + "\n")
    executable = output / "tiny-replay"
    command = ["rustc", "--edition=2024", "-O", str(HERE / "replay.rs"), "-o", str(executable),
               "-L", f"dependency={libraries['rcs'].parent}",
               "--extern", f"rcs={libraries['rcs']}",
               "--extern", f"serde_json={libraries['serde_json']}",
               "--extern", f"parallel={libraries['experimental_parallel']}"]
    subprocess.run(command, check=True, preexec_fn=cap())
    environment = os.environ.copy()
    environment["RAYON_NUM_THREADS"] = "4"
    subprocess.run([str(executable), str(selected_path), str(VECTOR), str(output), args.mode],
                   check=True, env=environment, preexec_fn=cap())
    metadata = {
        "runtime_source_commit": RUNTIME_SOURCE,
        "runtime_manifest_sha256": digest(args.runtime_manifest),
        "vector_sha256": VECTOR_SHA,
        "canonical379_sha256": CATALOGUE_SHA,
        "selected_sources_sha256": digest(selected_path),
        "source_files": {name: digest(HERE / name) for name in ("run.py", "trace.rs", "replay.rs")},
        "report_sha256": digest(output / "report.json"),
        "mode": args.mode,
        "native_workers": 4, "rayon_workers": 4,
        "address_space_cap_bytes": 24 << 30,
        "original_execution_gas": 52,
        "original_recorded_receipt_gas": 21116,
        "osaka_valid_signed_transaction": False,
        "timing_scope": "Single correctness-gate observations only; no throughput benchmark or gas/s claim",
    }
    (output / "replay-manifest.json").write_text(json.dumps(metadata, indent=2) + "\n")


if __name__ == "__main__":
    main()
