#!/usr/bin/env python3
"""Freeze the actual Cargo artifacts, then run allocator/profile controls serially."""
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
OUT = Path(sys.argv[1]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
if (OUT / 'manifest.json').exists():
    raise RuntimeError('use a new output directory; preserve previous measurements')


def sha(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


manifest = {
    'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
    'branch': subprocess.check_output(['git', 'branch', '--show-current'], cwd=ROOT, text=True).strip(),
    'rustflags': '-C target-cpu=native',
    'cpu': subprocess.check_output(['lscpu'], text=True),
    'address_space_limit_bytes': 24 << 30,
    'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
    'builds': {}, 'runs': [],
}
bins = {}
for allocator in ['system', 'jemalloc']:
    build = [json.loads(s) for s in (ROOT / f'.local/{allocator}-final-build.jsonl').read_text().splitlines() if s.startswith('{')]
    assert any(j.get('reason') == 'build-finished' and j['success'] for j in build)
    artifacts = [j for j in build if j.get('reason') == 'compiler-artifact' and j.get('target', {}).get('name') in
                 ['rcs', 'dense-boolean-profile', 'axis-rmfe-profile', 'rs64-audit-mixer']]
    runtime = OUT / 'runtime' / allocator
    runtime.mkdir(parents=True)
    records = []
    for artifact in artifacts:
        paths = [Path(artifact['executable'])] if artifact.get('executable') else [Path(p) for p in artifact['filenames'] if p.endswith('.rlib')]
        for source in paths:
            target = runtime / source.name
            shutil.copy2(source, target)
            records.append({'path': str(target), 'sha256': sha(target), 'bytes': target.stat().st_size})
            if artifact.get('executable'):
                bins[allocator, artifact['target']['name']] = target
    manifest['builds'][allocator] = {'cargo_artifacts': artifacts, 'runtime': records}


def save():
    (OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def run(name, argv):
    available = int(next(s.split()[1] for s in Path('/proc/meminfo').read_text().splitlines() if s.startswith('MemAvailable:'))) * 1024
    if available < 32 << 30:
        raise RuntimeError('less than 32 GiB available; do not start a timed run')
    started = time.monotonic()
    env = os.environ | {'RAYON_NUM_THREADS': '48', 'AXIS_BENCH_MODES': 'rs64,rmfe16,ordinary-current,ordinary'}
    with open(OUT / (name + '.log'), 'w') as log:
        result = subprocess.run(list(map(str, argv)), env=env, stdout=log, stderr=log, preexec_fn=cap)
    record = {'name': name, 'args': list(map(str, argv)), 'returncode': result.returncode,
              'wall_seconds': time.monotonic() - started, 'available_bytes_before': available}
    manifest['runs'].append(record)
    save()
    print(json.dumps(record), flush=True)
    if result.returncode:
        raise RuntimeError(f'{name} failed; see retained log')


save()
# Small complete proofs also check that the instrumentation observes the intended production paths.
for allocator in ['system', 'jemalloc']:
    for backend in ['rs64', 'rmfe16', 'ordinary']:
        name = f'preflight-{allocator}-{backend}'
        run(name, [bins[allocator, 'dense-boolean-profile'], backend, OUT / name, 256, '256', 1])
    name = f'preflight-mixer-{allocator}'
    run(name, [bins[allocator, 'rs64-audit-mixer'], '--backend', 'rs64', '--log-count', 8,
               '--rounds', 4, '--threads', 24, '--repeats', 1, '--profile', '--out-dir', OUT / name])

for allocator in ['system', 'jemalloc']:
    for backend in ['rs64', 'rmfe16', 'ordinary']:
        name = f'dense-{allocator}-{backend}'
        run(name, [bins[allocator, 'dense-boolean-profile'], backend, OUT / name, 8192, '18318,73274', 3])
    for bare in [False, True]:
        for backend in ['rmfe16', 'rs64', 'ordinary']:
            name = f'mixer-{"bare" if bare else "public"}-{allocator}-{backend}'
            run(name, [bins[allocator, 'rs64-audit-mixer'], '--backend', backend, '--log-count', 16,
                       '--rounds', 32, '--threads', 24, '--repeats', 3, '--profile', '--out-dir', OUT / name,
                       *(['--bare'] if bare else [])])
    name = f'kernel-{allocator}'
    run(name, [bins[allocator, 'axis-rmfe-profile'], OUT / name, '73274', 3])

manifest['finished_utc'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
save()
