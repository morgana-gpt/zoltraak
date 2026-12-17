#!/usr/bin/env bash
set -euo pipefail
if [ "$#" -ne 1 ]; then
  echo 'usage: benchmarks/storage-control/build.sh HDD_ARTIFACT_DIRECTORY' >&2
  exit 2
fi
source_root=$(git rev-parse --show-toplevel)
artifact_root=$(realpath -m -- "$1")
mkdir -p "$artifact_root"
cd "$source_root"
CARGO_TARGET_DIR="$artifact_root/native-target" RUSTFLAGS='-C target-cpu=native' \
  cargo build --locked --release --manifest-path tools/evm-message-proof/Cargo.toml \
  --message-format=json > "$artifact_root/cargo-build.jsonl"
python3 - "$source_root" "$artifact_root" <<'PY'
import hashlib, json, pathlib, subprocess, sys
source, output = map(pathlib.Path, sys.argv[1:])
artifacts = [json.loads(line) for line in (output/'cargo-build.jsonl').read_text().splitlines()]
def library(name):
    paths = {path for item in artifacts
             if item.get('reason') == 'compiler-artifact' and item['target']['name'] == name
             for path in item['filenames'] if path.endswith('.rlib')}
    if len(paths) != 1:
        raise RuntimeError(f'expected one {name} rlib, got {paths}')
    return pathlib.Path(paths.pop())
libraries = {alias: library(name) for alias, name in [
    ('rcs','rcs'), ('serde_json','serde_json'), ('tracing','tracing'),
    ('parallel','experimental_parallel'), ('leanvm_verifier','verifier')]}
executable = output/'storage-control-native'
command = ['rustc','--edition=2024','-O','-C','target-cpu=native',
           str(source/'benchmarks/storage-control/storage_control.rs'), '-o',str(executable),
           '-L',f'dependency={libraries["rcs"].parent}']
for alias, path in libraries.items():
    command += ['--extern',f'{alias}={path}']
subprocess.run(command, check=True)
def fingerprint(path):
    return {'path':str(path), 'bytes':path.stat().st_size,
            'sha256':hashlib.sha256(path.read_bytes()).hexdigest()}
manifest = {
    'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=source,text=True).strip(),
    'tracked_changes':subprocess.check_output(['git','diff','--stat','HEAD'],cwd=source,text=True),
    'native_flags':'-C target-cpu=native', 'link_command':command,
    'rustc':subprocess.check_output(['rustc','-Vv'],text=True),
    'executable':fingerprint(executable),
    'libraries':{alias:fingerprint(path) for alias,path in libraries.items()},
    'harness_sources':[fingerprint(source/path) for path in [
        'benchmarks/storage-control/storage_control.rs',
        'benchmarks/storage-control/support/profile.rs',
        'benchmarks/storage-control/support/rusage.rs']],
    'proof_runs':0}
(output/'build-manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(executable)
PY
