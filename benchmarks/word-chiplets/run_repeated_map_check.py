#!/usr/bin/env python3
"""Compile the exact compact-map core against hash-checked frozen libraries.

Only this small native/portable algebra fixture is compiled. No backend build,
protocol proof, benchmark or expanded production matrix is created.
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
    core = root / "src/word_chiplets/repeated_map.rs"
    oracle = root / "benchmarks/word-chiplets/repeated_map_check.rs"
    source = output / "standalone.rs"
    # Include the SAME core source, with its actual public error type. The old
    # frozen crate need not already export the new repeated_map module.
    prefix = "pub use rcs::{Error,ErrorPath,Result,K,ErrorType,description,word_chiplets};\n"
    prefix += f'#[path="{core}"] mod repeated_map;\n'
    prefix += "use repeated_map::{RepeatedBlock,RepeatedMap};\n"
    text = oracle.read_text().replace("//!", "//").replace(
        "    word_chiplets::repeated_map::{RepeatedBlock, RepeatedMap},\n", ""
    ).replace(
        "type Outcome<T> = Result<T, Box<dyn std::error::Error>>;",
        "type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;",
    )
    source.write_text(prefix + text)
    manifest = dict(
        scope=__doc__, source_commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        core_sha256=sha(core), oracle_sha256=sha(oracle), standalone_sha256=sha(source),
        reference_manifest=str(args.runtime_manifest.resolve()),
        reference_manifest_sha256=sha(args.runtime_manifest),
        libraries=reference["libraries"], runs=[],
    )
    for mode in ["native", "portable"]:
        executable = output / mode
        command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source)]
        if mode == "native":
            command += ["--cfg", 'feature="prover"']
        for alias, target in [("rcs", "rcs"), ("serde", "serde"),
                              ("serde_json", "serde_json"), ("primitives", "experimental_primitives")]:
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
