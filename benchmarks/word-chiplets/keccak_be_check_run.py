#!/usr/bin/env python3
"""Run the BE gate and exact retained LE/side-17 proof comparisons.

This compiles only the three small retained drivers against a frozen actual
Cargo consumer graph. It never builds a backend or mutates dependency pins.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("runtime_manifest", type=Path)
    parser.add_argument("be_source_json", type=Path)
    parser.add_argument("fresh_output", type=Path)
    parser.add_argument(
        "--retained-le",
        type=Path,
        default=Path(
            "/home/codex/work/evm-message-proof-artifacts/word-chiplets/keccak-dsl-v1"
        ),
    )
    parser.add_argument(
        "--retained-side17",
        type=Path,
        default=Path(
            "/home/codex/work/evm-message-proof-artifacts/word-chiplets/"
            "keccak-adapter-v1/keccak/side17-reference-result"
        ),
    )
    args = parser.parse_args()
    out = args.fresh_output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    runtime = json.loads(args.runtime_manifest.read_text())
    libraries = runtime["libraries"]
    for library in libraries:
        assert digest(Path(library["frozen"])) == library["sha256"], library

    def target(name):
        matches = [entry for entry in libraries if entry["target"] == name]
        assert len(matches) == 1, (name, matches)
        return matches[0]

    fork_revision = "202fbd13a6e521e406ddf449320ca935b72e2cd5"
    shared_revision = "14dd27313b57f291d5480d2b0fdfbb2c55f55314"
    for name in ["experimental_keccak_gkr", "experimental_pcs", "verifier"]:
        identity = target(name)["package_id"]
        assert "morgana-gpt/leanVM" in identity and fork_revision in identity, identity
    for name in [
        "experimental_primitives",
        "experimental_parallel",
        "fiat_shamir_prover",
    ]:
        identity = target(name)["package_id"]
        assert "morgana-proofs/leanVM" in identity and shared_revision in identity, identity

    sources = Path(__file__).resolve().parent
    aliases = [
        ("rcs", "rcs"),
        ("primitives", "experimental_primitives"),
        ("parallel", "experimental_parallel"),
        ("serde_json", "serde_json"),
        ("rayon", "rayon"),
        ("keccak256", "keccak256"),
        ("leanvm_verifier", "verifier"),
        ("tracing", "tracing"),
    ]
    manifest = {
        "scope": "BE specialized Keccak and old LE/side-17 byte preservation; no SHA3 claim",
        "runtime_manifest": str(args.runtime_manifest.resolve()),
        "runtime_manifest_sha256": digest(args.runtime_manifest),
        "source_commit": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=sources, text=True
        ).strip(),
        "fork_revision": fork_revision,
        "shared_revision": shared_revision,
        "runtime_libraries_hash_checked": len(libraries),
        "be_source_json": str(args.be_source_json.resolve()),
        "be_source_sha256": digest(args.be_source_json),
        "runs": [],
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    runs = [
        (
            "be",
            "keccak_be_check.rs",
            [str(args.be_source_json.resolve()), str(out / "be-result")],
        ),
        (
            "le",
            "keccak_dsl_check.rs",
            [
                str((args.retained_le / "keccak-sources.json").resolve()),
                str(out / "le-result/report.json"),
            ],
        ),
        ("side17", "keccak_side17_compat.rs", [str(out / "side17-result")]),
    ]
    (out / "le-result").mkdir()
    for name, source, arguments in runs:
        executable = out / name
        command = [
            "rustc",
            "--edition=2024",
            "-C",
            "opt-level=3",
            "-C",
            "target-cpu=native",
            str(sources / source),
        ]
        for alias, library in aliases:
            command += ["--extern", f"{alias}={target(library)['frozen']}"]
        dependency_directories = sorted(
            {str(Path(entry["frozen"]).parent) for entry in libraries}
        )
        for directory in dependency_directories:
            command += ["-L", f"dependency={directory}"]
        command += ["-o", str(executable)]
        with (out / f"{name}-build.log").open("w") as log:
            subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=True)
        run = [str(executable), *arguments]
        with (out / f"{name}-run.log").open("w") as log:
            child = subprocess.Popen(
                run,
                stdout=log,
                stderr=subprocess.STDOUT,
                env={**os.environ, "RAYON_NUM_THREADS": "4"},
                preexec_fn=limits,
            )
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        manifest["runs"].append(
            {
                "name": name,
                "driver_source_sha256": digest(sources / source),
                "compile": command,
                "run": run,
                "executable_sha256": digest(executable),
                "returncode": child.returncode,
                "peak_rss_kib": usage.ru_maxrss,
            }
        )
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        assert child.returncode == 0, (out / f"{name}-run.log").read_text()

    comparisons = []
    for name, reference, candidate in [
        ("LE", args.retained_le, out / "le-result"),
        ("side17", args.retained_side17, out / "side17-result"),
    ]:
        proofs = sorted(candidate.glob("*.proof"))
        assert proofs
        for path in proofs:
            retained = reference / path.name
            assert path.read_bytes() == retained.read_bytes(), (name, path.name)
            comparisons.append(
                {
                    "family": name,
                    "proof": path.name,
                    "retained": str(retained.resolve()),
                    "bytes": path.stat().st_size,
                    "sha256": digest(path),
                }
            )
    manifest["retained_streams_byte_identical"] = comparisons
    manifest["proof_sha256"] = {
        str(path.relative_to(out)): digest(path) for path in out.glob("*-result/*.proof")
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps({"retained_streams_byte_identical": len(comparisons)}))


if __name__ == "__main__":
    main()
