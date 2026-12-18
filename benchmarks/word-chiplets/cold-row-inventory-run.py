#!/usr/bin/env python3
"""Compile only the tiny static extractor against hash-checked frozen libraries."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    source = Path(__file__).with_name("cold_catalogue_rows.rs").resolve()
    manifest_path = Path("/home/codex/work/evm-message-proof-artifacts/word-chiplets/single-local-narrow-v1/runtime-manifest.json")
    catalogue = Path("/home/codex/work/evm-message-proof-artifacts/word-chiplets/catalogue-integration-415-v1/catalogue.json")
    expected_source = "e32ca14e25309771142a339d761e86fd2f50236a"
    expected_manifest = "8b5ae6d81969bd19534be4c57d969a2527bf86ea93f9aace190af27b6df1e85e"
    expected_catalogue = "9f706f85cdbbb9281ca1eb1ab7007d1d9725451318582121b86308572e117bb5"
    assert sha256(manifest_path) == expected_manifest
    assert sha256(catalogue) == expected_catalogue
    manifest = json.loads(manifest_path.read_text())
    assert manifest["compiled_source_commit"] == expected_source
    libraries = manifest["libraries"]
    for library in libraries:
        assert sha256(library["frozen"]) == library["sha256"], library["target"]
    extern = {}
    for target in ("rcs", "serde_json"):
        found = [x for x in libraries if x["target"] == target]
        assert len(found) == 1, target
        extern[target] = found[0]["frozen"]
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    executable = output / "cold-catalogue-rows"
    command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source), "-o", str(executable)]
    for directory in sorted({str(Path(x["frozen"]).parent) for x in libraries}):
        command += ["-L", "dependency=" + directory]
    for target, path in extern.items():
        command += ["--extern", target + "=" + path]
    env = dict(os.environ, RAYON_NUM_THREADS="4")
    with (output / "compile.log").open("wb") as log:
        subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT,
                       env=env, preexec_fn=limits)
    result_path = output / "rows.json"
    with (output / "extraction.log").open("wb") as log:
        subprocess.run([str(executable), str(catalogue), str(result_path)], check=True,
                       stdout=log, stderr=subprocess.STDOUT, env=env, preexec_fn=limits)
    result = json.loads(result_path.read_text())
    assert result["source_count"] == 415
    assert result["ordinary_lowered_sources"] == 397
    assert result["distinguished_sources_not_lowered"] == 18
    record = {
        "scope": "static source-descriptor extraction only; no backend build, witness, proof or timing",
        "extractor_source": str(source), "extractor_sha256": sha256(source),
        "runner_sha256": sha256(__file__),
        "compiled_backend_source": expected_source,
        "runtime_manifest": str(manifest_path), "runtime_manifest_sha256": expected_manifest,
        "libraries_hash_checked": len(libraries),
        "catalogue": str(catalogue), "catalogue_sha256": expected_catalogue,
        "compile_command": command,
        "rustc_version": subprocess.check_output(["rustc", "-Vv"], text=True),
        "executable_sha256": sha256(executable),
        "result_sha256": sha256(result_path),
        "all_commands_foreground_and_waited": True,
    }
    (output / "extraction-manifest.json").write_text(json.dumps(record, indent=2) + "\n")
    print(json.dumps({k: v for k, v in result.items() if k != "records"}, indent=2))


if __name__ == "__main__":
    main()
