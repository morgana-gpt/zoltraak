#!/usr/bin/env python3
"""Freeze Cargo-reported native libraries, build one driver, and run serially."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('out', type=Path)
parser.add_argument('--frozen-dir', type=Path, default=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/transforms-whir'))
parser.add_argument('--manifest', default='transform-proof-manifest.json')
parser.add_argument('--expected-source', default='4d8d203b93f6bf576067d5ad525e38edb05df262')
args = parser.parse_args()
OUT = args.out.resolve()
OUT.mkdir(parents=True, exist_ok=False)
FROZEN = args.frozen_dir.resolve()
manifest_path = FROZEN / args.manifest
base = json.loads(manifest_path.read_text())
assert base['source_commit'] == args.expected_source
cargo_json = FROZEN / base.get('cargo_artifact_json', 'word-transform-build.jsonl')
build = [json.loads(s) for s in cargo_json.read_text().splitlines() if s.startswith('{')]
artifacts = [j for j in build if j.get('reason') == 'compiler-artifact']
runtime = OUT / 'runtime'
runtime.mkdir()


def sha(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


libraries = {}
records = []
for artifact in artifacts:
    for original in artifact['filenames']:
        if not original.endswith(('.rlib', '.so')):
            continue
        source = Path(original)
        if artifact['target']['name'] == 'rcs':
            record = next(a for a in base['artifacts'] if a['name'].endswith('.rlib'))
            source = Path(record['retained_path'])
            assert sha(source) == record['sha256']
        target = runtime / source.name
        shutil.copy2(source, target)
        libraries[artifact['target']['name']] = target
        records.append({'cargo_path': original, 'frozen_path': str(target), 'sha256': sha(target), 'bytes': target.stat().st_size})
aliases = {'rcs': 'rcs', 'primitives': 'experimental_primitives', 'parallel': 'experimental_parallel', 'serde_json': 'serde_json', 'rayon': 'rayon'}
executable = runtime / 'load-profile'
command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native', str(ROOT / 'benchmarks/word-chiplets/load_profile.rs')]
for alias, name in aliases.items():
    command.extend(['--extern', f'{alias}={libraries[name]}'])
command.extend(['-L', f'dependency={runtime}', '-o', str(executable)])
manifest = {'scope': 'complete mock WordProgram proofs and separate tiling diagnostics; no EVM performance claim',
            'driver_source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
            'driver_file_sha256': sha(ROOT / 'benchmarks/word-chiplets/load_profile.rs'),
            'rcs_source_commit': base['source_commit'], 'root_frozen_manifest_sha256': sha(manifest_path),
            'build_command': command, 'libraries': records, 'allocator': 'system', 'workers': 4,
            'address_space_limit_bytes': 24 << 30, 'cargo_artifact_json_sha256': sha(cargo_json),
            'cpu': subprocess.check_output(['lscpu'], text=True), 'runs': [],
            'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}


def save():
    (OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')


save()
with (OUT / 'build.log').open('w') as log:
    result = subprocess.run(command, stdout=log, stderr=log)
if result.returncode:
    raise RuntimeError('driver build failed; retained build.log')
manifest['executable_sha256'] = sha(executable)
save()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


for name, counts, rounds, micros, mode in [('smoke', '64', '1', '3', 'smoke'), ('measured', '4096,65536', '3', '15', 'full')]:
    available = int(next(s.split()[1] for s in Path('/proc/meminfo').read_text().splitlines() if s.startswith('MemAvailable:'))) * 1024
    if available < 32 << 30:
        raise RuntimeError('less than 32 GiB available before run')
    args = [str(executable), str(OUT / name), counts, rounds, '4', micros, mode]
    started = time.monotonic()
    with (OUT / f'{name}.log').open('w') as log:
        result = subprocess.run(args, stdout=log, stderr=log, env=os.environ | {'RAYON_NUM_THREADS': '4'}, preexec_fn=cap)
    record = {'name': name, 'args': args, 'returncode': result.returncode, 'wall_seconds': time.monotonic() - started, 'available_bytes_before': available}
    manifest['runs'].append(record)
    save()
    print(json.dumps(record), flush=True)
    if result.returncode:
        raise RuntimeError(f'{name} failed; retained log')
manifest['finished_utc'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
save()
