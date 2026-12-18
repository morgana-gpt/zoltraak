#!/usr/bin/env python3
"""Freeze one exact combined runtime and run the paired complete-proof driver."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('out', type=Path)
parser.add_argument('--frozen-dir', type=Path, required=True)
parser.add_argument('--manifest', required=True)
parser.add_argument('--expected-source', required=True)
parser.add_argument('--cargo-json', type=Path)
args = parser.parse_args()
OUT = args.out.resolve()
OUT.mkdir(parents=True, exist_ok=False)
FROZEN = args.frozen_dir.resolve()
manifest_path = FROZEN / args.manifest
base = json.loads(manifest_path.read_text())
assert base['source_commit'] == args.expected_source
cargo_json = args.cargo_json or base.get('cargo_artifact_json')
if cargo_json is None:
    raise RuntimeError('provide --cargo-json when the frozen manifest does not identify it')
cargo_json = FROZEN / cargo_json
build = [json.loads(line) for line in cargo_json.read_text().splitlines() if line.startswith('{')]
shutil.copy2(cargo_json, OUT / 'cargo-artifacts.jsonl')
shutil.copy2(manifest_path, OUT / 'frozen-runtime-manifest.json')
runtime = OUT / 'runtime'
runtime.mkdir()


def sha(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


records = []
libraries = {}
for artifact in build:
    if artifact.get('reason') != 'compiler-artifact':
        continue
    for original in artifact['filenames']:
        if not original.endswith(('.rlib', '.so')):
            continue
        source = Path(original)
        if artifact['target']['name'] == 'rcs':
            pinned = next(a for a in base['artifacts'] if a['name'].endswith('.rlib'))
            source = Path(pinned['retained_path'])
            assert sha(source) == pinned['sha256']
        target = runtime / source.name
        shutil.copy2(source, target)
        libraries[artifact['target']['name']] = target
        records.append({'cargo_path': original, 'frozen_path': str(target),
                        'sha256': sha(target), 'bytes': target.stat().st_size})

source = ROOT / 'benchmarks/word-chiplets/old_new_add.rs'
executable = runtime / 'old-new-add'
command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native', str(source)]
for alias, crate in {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'serde_json': 'serde_json', 'rayon': 'rayon', 'leanvm_verifier': 'verifier'}.items():
    command += ['--extern', f'{alias}={libraries[crate]}']
command += ['-L', f'dependency={runtime}', '-o', str(executable)]
manifest = {'scope': 'paired complete old v14 Boolean/Rs64 and word Add64 + identical entry permutation, not EVM',
            'source_commit': base['source_commit'], 'driver_source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
            'driver_file_sha256': sha(source), 'frozen_manifest_sha256': sha(manifest_path),
            'cargo_artifact_json_sha256': sha(cargo_json), 'command': command, 'libraries': records,
            'allocator': 'system', 'native_workers': 4, 'rayon_workers': 4,
            'address_space_limit_bytes': 24 << 30, 'runs': [],
            'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
            'cpu': subprocess.check_output(['lscpu'], text=True)}


def save():
    (OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')


save()
with (OUT / 'build.log').open('w') as log:
    result = subprocess.run(command, stdout=log, stderr=log)
assert result.returncode == 0, 'driver compilation failed; retained build.log'
manifest['executable_sha256'] = sha(executable)
save()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


for phase, counts, rounds in [('smoke', '64', '1'), ('measured', '4096,65536', '3')]:
    available = int(next(line.split()[1] for line in Path('/proc/meminfo').read_text().splitlines()
                         if line.startswith('MemAvailable:'))) * 1024
    assert available >= 32 << 30, 'less than 32 GiB available before proof run'
    command = [str(executable), str(OUT / phase), counts, rounds, '4']
    started = time.monotonic()
    with (OUT / (phase + '.log')).open('w') as log:
        result = subprocess.run(command, stdout=log, stderr=log,
                                env=os.environ | {'RAYON_NUM_THREADS': '4'}, preexec_fn=cap)
    record = {'phase': phase, 'command': command, 'returncode': result.returncode,
              'wall_seconds': time.monotonic() - started, 'available_bytes_before': available}
    manifest['runs'].append(record)
    save()
    print(json.dumps(record), flush=True)
    assert result.returncode == 0, 'proof run failed; retained log'
manifest['finished_utc'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
save()
