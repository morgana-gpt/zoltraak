#!/usr/bin/env python3
"""Run exact production-kernel extracts against scalar correctness oracles."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
manifest_path = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(exist_ok=False, parents=True)
manifest = json.loads(manifest_path.read_text())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def item(text, signature):
    start = text.index(signature)
    first = text.index("{", start)
    depth = 1
    end = first + 1
    while depth:
        depth += (text[end] == "{") - (text[end] == "}")
        end += 1
    return text[start:end]


tables_path = ROOT / "src/verifier/prover/tables.rs"
layer_path = ROOT / "src/verifier/prover/layer.rs"
rs_path = ROOT / "src/verifier/prover/rs64.rs"
cubic_path = ROOT / "src/verifier/prover/cubic.rs"
word_affine_path = ROOT / "src/verifier/prover/tables/word_affine.rs"
word_input_path = ROOT / "src/verifier/prover/tables/word_input.rs"
synthetic_path = ROOT / "benchmarks/component-packing/synthetic.rs"
for path in [tables_path, layer_path, rs_path, cubic_path, word_affine_path, word_input_path, synthetic_path]:
    relative = str(path.relative_to(ROOT))
    assert sha(path) == manifest["source_sha256"][relative], ("source differs from frozen runtime", relative)
tables, layer, rs = (path.read_text() for path in [tables_path, layer_path, rs_path])
pieces = [
    "#[derive(Clone, Debug)]\n" + item(tables, "pub(super) enum Column"),
    "#[derive(Clone)]\n" + item(tables, "pub(super) enum Values"),
    item(tables, "impl Values"),
    item(tables, "pub(super) struct Part"),
    item(layer, "struct ComponentPack"),
    item(layer, "fn component_packs("),
    # The direct method only matches this production enum variant. The other
    # variants require unrelated native-map dependencies and cannot reach it.
    "enum Map {\n" + item(tables, "    Boolean {").strip() + ",\n}",
    item(tables, "pub(super) struct ComponentMaps"),
    "impl ComponentMaps {\n" + item(tables, "    fn from_channels(") + "\n"
    + item(tables, "    pub(super) fn word_boolean_pack(") + "\n"
    + item(tables, "    pub(super) fn word_boolean_pack_columns<") + "\n"
    + item(tables, "    fn boolean_pack(") + "\n"
    + item(tables, "    fn boolean_pack_batched(") + "\n}",
    item(rs, "pub(crate) struct Operands"),
    item(rs, "impl Operands"),
    item(rs, "pub(crate) fn fold("),
    item(rs, "pub(crate) fn fold_blocked("),
    item(rs, "pub(crate) fn normalize("),
]
generated = out / "production_extract.rs"
generated.write_text("\n\n".join(pieces) + "\n")
cubic = cubic_path.read_text()
cubic_generated = out / "cubic_extract.rs"
cubic_generated.write_text("\n\n".join([
    item(cubic, "pub(super) struct Row"),
    item(cubic, "pub(super) struct Weight"),
    "impl Cubic {\n" + item(cubic, "fn tail(") + "\n" + item(cubic, "fn dense_message_blocked(")
    + "\n" + item(cubic, "fn factored_message(") + "\n" + item(cubic, "fn factored_moments<") + "\n}",
    item(cubic, "pub(crate) fn local_round_part("),
]) + "\n")
libraries = manifest.get("libraries", [])
if isinstance(libraries, dict):
    libraries = list(libraries.values())
paths = {}
for library in libraries:
    if not isinstance(library, dict):
        continue
    path = Path(library.get("frozen", library.get("path", "")))
    target = library.get("target", library.get("name", ""))
    if path.is_file():
        if "sha256" in library:
            assert sha(path) == library["sha256"], path
        paths[target] = path
runtime = manifest_path.parent / "runtime"
for target in ["experimental_parallel", "experimental_primitives", "experimental_keccak_gkr", "serde_json", "rcs"]:
    if target not in paths:
        found = list(runtime.glob(f"lib{target}-*.rlib"))
        assert len(found) == 1, (target, found)
        paths[target] = found[0]
command = ["rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "target-cpu=native", str(ROOT / "benchmarks/component-packing/unit_check.rs")]
for alias, target in [("parallel", "experimental_parallel"), ("primitives", "experimental_primitives"), ("donor", "experimental_keccak_gkr"), ("serde_json", "serde_json"), ("rcs", "rcs")]:
    command += ["--extern", f"{alias}={paths[target]}"]
command += ["-L", f"dependency={paths['experimental_primitives'].parent}", "-o", str(out / "check")]
environment = os.environ.copy()
environment["COMPONENT_PACK_UNIT_SOURCE"] = str(generated)
environment["COMPONENT_PACK_CUBIC_SOURCE"] = str(cubic_generated)
environment["RAYON_NUM_THREADS"] = "4"
build = subprocess.run(command, env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
(out / "build.log").write_text(build.stdout)
assert build.returncode == 0, build.stdout
run = subprocess.run([str(out / "check")], env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
(out / "run.log").write_text(run.stdout)
assert run.returncode == 0, run.stdout
report = {
    "scope": "exact source-extracted production kernels against independent scalar oracles; not timing",
    "frozen_runtime_manifest_sha256": sha(manifest_path),
    "source_sha256": {str(path.relative_to(ROOT)): sha(path) for path in [tables_path, layer_path, rs_path, cubic_path, word_affine_path, word_input_path, synthetic_path, ROOT / "benchmarks/component-packing/unit_check.rs"]},
    "extracted_source_sha256": sha(generated),
    "extracted_cubic_source_sha256": sha(cubic_generated),
    "libraries_sha256": {target: sha(path) for target, path in paths.items()},
    "compile": command,
    "result": json.loads(run.stdout.strip().splitlines()[-1]),
}
(out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report["result"]))
