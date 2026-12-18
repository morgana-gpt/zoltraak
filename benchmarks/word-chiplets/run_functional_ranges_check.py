#!/usr/bin/env python3
"""Check exact interval APIs with frozen fields, without a backend rebuild.

The unchanged helper/bridge source is included directly. Rank1Term's exact
implementation prefix is extracted before the unrelated WordLayout impl;
the combined runtime gate must separately compile the full public module.
This executable makes no protocol-proof or timing claim.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    output = args.out.resolve()
    output.mkdir()
    reference = json.loads(args.runtime_manifest.read_text())
    for library in reference["libraries"]:
        assert sha(Path(library["frozen"])) == library["sha256"], library["target"]
    libraries = {library["target"]: library["frozen"] for library in reference["libraries"]}
    helper = root / "src/word_chiplets/weight_table.rs"
    bridge = root / "src/word_chiplets/bit_bridge.rs"
    functional = root / "src/word_chiplets/functional.rs"
    oracle = root / "benchmarks/word-chiplets/functional_ranges_check.rs"
    text = functional.read_text()
    prefix = text[text.index("#[derive(Clone, Debug, PartialEq, Eq)]"):text.index("impl WordLayout")]
    rank1 = output / "rank1-source.rs"
    rank1.write_text(
        "use crate::{E,Error,ErrorPath,Result}; use super::tiling::ChipletId;\n"
        "fn invalid(s: &'static str)->Error {Error::new(ErrorPath::Description,crate::ErrorType::MustNotHappen,s)}\n"
        + prefix
    )
    text = oracle.read_text().replace("//!", "//").replace(
        '#[path = "../../src/word_chiplets/weight_table.rs"]', f'#[path = "{helper}"]')
    start, end = text.index("use rcs::{"), text.index("use serde_json::json;")
    text = text[:start] + (
        "use local::{bit_bridge::{MAP_CHALLENGES,RingMap},functional::Rank1Term,tiling::ChipletId};\n"
    ) + text[end:]
    text = text.replace("type Outcome<T> = Result<T, Box<dyn std::error::Error>>;",
                        "type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;")
    wrapper = "pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result};\n"
    wrapper += "mod local { pub use rcs::word_chiplets::tiling;\n"
    wrapper += f'#[path="{helper}"] pub mod weight_table;\n'
    wrapper += f'#[path="{bridge}"] pub mod bit_bridge;\n'
    wrapper += f'#[path="{rank1}"] pub mod functional;\n' + "}\n"
    source = output / "standalone.rs"
    source.write_text(wrapper + text)
    manifest = dict(
        scope=__doc__, source_commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        reference_manifest=str(args.runtime_manifest.resolve()),
        reference_manifest_sha256=sha(args.runtime_manifest),
        libraries=reference["libraries"], source_sha256={
            str(path): sha(path) for path in [helper, bridge, functional, oracle, source, rank1]
        }, runs=[],
    )
    for mode in ["native", "portable"]:
        executable = output / mode
        command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source)]
        if mode == "native":
            command += ["--cfg", 'feature="prover"']
        for alias, target in [("rcs", "rcs"), ("serde_json", "serde_json"),
                              ("primitives", "experimental_primitives"),
                              ("leanvm_verifier", "verifier"), ("tracing", "tracing")]:
            command += ["--extern", f"{alias}={libraries[target]}"]
        command += ["-L", f'dependency={Path(libraries["rcs"]).parent}', "-o", str(executable)]
        with (output / f"{mode}-build.log").open("w") as log:
            subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=True)
        with (output / f"{mode}.json").open("w") as log:
            subprocess.run([str(executable)], stdout=log, stderr=subprocess.STDOUT, check=True)
        manifest["runs"].append(dict(mode=mode, command=command, returncode=0,
            executable_sha256=sha(executable), output_sha256=sha(output / f"{mode}.json")))
        (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        print(mode, (output / f"{mode}.json").read_text().strip())


if __name__ == "__main__":
    main()
