#!/usr/bin/env python3
"""Freeze actual Cargo artifacts and check the stock mixed compiler bridge.

This is a correctness gate, not the requested native-word/Boolean-only ring
endpoint or a timing comparison. It builds only this standalone fixture.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo-json", type=Path, required=True)
    parser.add_argument("--compiled-commit", required=True)
    parser.add_argument("--catalogue", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--fixture", default="single_local_evm_check.rs")
    parser.add_argument("--extra-input", type=Path, action="append", default=[])
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    out = args.out.resolve()
    out.mkdir(exist_ok=True)
    runtime = out / "runtime"
    runtime.mkdir()
    records = []
    libraries = {}
    for line in args.cargo_json.read_text().splitlines():
        artifact = json.loads(line)
        if artifact.get("reason") != "compiler-artifact":
            continue
        for filename in artifact["filenames"]:
            if not filename.endswith((".rlib", ".so")):
                continue
            source = Path(filename)
            frozen = runtime / source.name
            shutil.copy2(source, frozen)
            assert digest(source) == digest(frozen)
            record = dict(
                target=artifact["target"]["name"],
                package_id=artifact["package_id"],
                original=str(source),
                frozen=str(frozen),
                sha256=digest(frozen),
            )
            records.append(record)
            libraries[record["target"]] = frozen
    source = root / "benchmarks/word-chiplets" / args.fixture
    executable = out / "check"
    command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source)]
    for alias, target in [("rcs", "rcs"), ("parallel", "experimental_parallel"),
                          ("serde_json", "serde_json")]:
        command += ["--extern", f"{alias}={libraries[target]}"]
    command += ["-L", f"dependency={runtime}", "-o", str(executable)]
    manifest = dict(
        scope=__doc__, compiled_source_commit=args.compiled_commit,
        fixture_source_commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        fixture_sha256=digest(source),
        extra_inputs=[dict(path=str(path.resolve()),sha256=digest(path)) for path in args.extra_input],
        cargo_json_sha256=digest(args.cargo_json),
        catalogue=str(args.catalogue.resolve()), catalogue_sha256=digest(args.catalogue),
        libraries=records, compile_command=command, rayon_workers=4, native_workers=4,
    )
    manifest_path = out / "runtime-manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    with (out / "fixture-build.log").open("w") as log:
        subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=True)
    run = [str(executable), str(args.catalogue.resolve()),
           *[str(path.resolve()) for path in args.extra_input], str(out / "result")]
    manifest.update(executable_sha256=digest(executable), run_command=run)
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")

    def cap():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))

    with (out / "fixture-run.log").open("w") as log:
        child = subprocess.Popen(run, env={**os.environ, "RAYON_NUM_THREADS": "4"},
                                 stdout=log, stderr=subprocess.STDOUT, preexec_fn=cap)
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    manifest.update(returncode=child.returncode, peak_rss_kib=usage.ru_maxrss)
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    if child.returncode != 0:
        raise RuntimeError((out / "fixture-run.log").read_text())
    print((out / "result/report.json").read_text())


if __name__ == "__main__":
    main()
