#!/usr/bin/env python3
"""Check repeated transport and retain existing complete proof streams; no timings."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("runtime_manifest", type=Path)
parser.add_argument("fresh_output", type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
out = args.fresh_output.resolve()
out.mkdir(parents=True, exist_ok=False)
reference = Path("/home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1")
runtime = json.loads(args.runtime_manifest.read_text())


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


for entry in runtime["libraries"]:
    assert sha(entry["frozen"]) == entry["sha256"], entry
libs = {entry["target"]: entry["frozen"] for entry in runtime["libraries"]}
manifest = {
    "scope": __doc__,
    "compiled_source_commit": runtime["compiled_source_commit"],
    "driver_source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
    "runtime_manifest": str(args.runtime_manifest.resolve()),
    "runtime_manifest_sha256": sha(args.runtime_manifest),
    "library_hashes_checked": len(libs),
    "steps": [],
}


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def run(name, command):
    with (out / f"{name}.log").open("w") as log:
        child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                                 env={**os.environ, "RAYON_NUM_THREADS": "4"}, preexec_fn=limits)
        try:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        finally:
            if child.returncode is None:
                child.terminate()
                child.wait()
    manifest["steps"].append({"name": name, "command": command, "returncode": child.returncode,
                              "peak_rss_kib": usage.ru_maxrss, "log_sha256": sha(out / f"{name}.log")})
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    assert child.returncode == 0, (out / f"{name}.log").read_text()[-8000:]


aliases = [("rcs", "rcs"), ("parallel", "experimental_parallel"), ("primitives", "experimental_primitives"),
           ("serde_json", "serde_json"), ("rayon", "rayon"), ("leanvm_verifier", "verifier"), ("tracing", "tracing")]
for name, source, extra in [
    ("repeated", "repeated_blocks_check.rs", []),
    ("staged", "staged_check.rs", []),
    ("fused", "fused_transport_check.rs", ["--cfg", "packed_first_api"]),
]:
    executable = out / name
    command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native",
               str(root / "benchmarks/word-chiplets" / source), *extra]
    for alias, target in aliases:
        command += ["--extern", f"{alias}={libs[target]}"]
    for directory in sorted({str(Path(v).parent) for v in libs.values()}):
        command += ["-L", f"dependency={directory}"]
    command += ["-o", str(executable)]
    run(f"{name}-compile", command)
    command = [str(executable), str(out / f"{name}-result")]
    if name == "staged":
        command += ["/home/codex/work/evm-message-proof-artifacts/word-chiplets/factored-opening-v1/comparison",
                    "/home/codex/work/evm-message-proof-artifacts/word-chiplets/staged-comparison-v1"]
    run(f"{name}-run", command)
    if name != "repeated":
        proofs = sorted((out / f"{name}-result").glob("*.proof"))
        retained = reference / f"{name}-result"
        assert {p.name for p in proofs} == {p.name for p in retained.glob("*.proof")}
        for proof in proofs:
            assert proof.read_bytes() == (retained / proof.name).read_bytes(), proof.name
        manifest[f"{name}_retained_streams_byte_identical"] = len(proofs)

run("be-retained", ["python3", str(root / "benchmarks/word-chiplets/keccak_be_check_run.py"),
    str(args.runtime_manifest.resolve()),
    "/home/codex/work/evm-message-proof-artifacts/word-chiplets/keccak-be-integration-v1/be-control-sources.json",
    str(out / "be-controls")])
manifest["repeated_report"] = json.loads((out / "repeated-result/report.json").read_text())
manifest["proof_sha256"] = {str(p.relative_to(out)): sha(p) for p in out.rglob("*.proof")}
manifest["source_sha256"] = {source: sha(root / "benchmarks/word-chiplets" / source) for source in
    ["repeated_blocks_check.rs", "staged_check.rs", "fused_transport_check.rs", "keccak_be_check.rs"]}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
print(json.dumps({k: v for k, v in manifest.items() if k.endswith("identical")}))
print(json.dumps({k: v for k, v in manifest["repeated_report"].items() if k != "records"}))
