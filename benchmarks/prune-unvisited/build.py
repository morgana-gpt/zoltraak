#!/usr/bin/env python3
"""Link the diagnostic against a hash-checked frozen native runtime; no proofs."""
from pathlib import Path
import hashlib, json, subprocess, sys
runtime_path = Path(sys.argv[1]).resolve()
output = Path(sys.argv[2]).resolve()
output.mkdir(parents=True, exist_ok=True)
runtime = json.loads(runtime_path.read_text())
for record in runtime["files"]:
    assert hashlib.sha256(Path(record["path"]).read_bytes()).hexdigest() == record["sha256"], record["path"]
source = Path(__file__).resolve().with_name("evm_workload_scaling.rs")
libraries = [record["path"] for record in runtime["files"][:5]]
command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=native", str(source), "-o", str(output / "experiment-native"), "-L", "dependency=" + str(Path(libraries[0]).parent)]
for name, library in zip(["rcs", "serde_json", "tracing", "parallel", "leanvm_verifier"], libraries):
    command.extend(["--extern", name + "=" + library])
subprocess.run(command, check=True)
files = [source, source.parent / "support/profile.rs", source.parent / "support/rusage.rs", output / "experiment-native"]
manifest = {"runtime_manifest": runtime, "runtime_manifest_sha256": hashlib.sha256(runtime_path.read_bytes()).hexdigest(), "link_command": command, "files": [{"path": str(path), "bytes": path.stat().st_size, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()} for path in files]}
(output / "build-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
