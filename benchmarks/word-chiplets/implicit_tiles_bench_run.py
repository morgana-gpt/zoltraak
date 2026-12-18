#!/usr/bin/env python3
"""Match four fixtures across two byte-identical prover implementations."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('out', type=Path)
parser.add_argument('--reference-manifest', required=True, type=Path)
parser.add_argument('--candidate-manifest', required=True, type=Path)
parser.add_argument('--opening-mode', choices=['staged', 'direct'], default='staged')
parser.add_argument('--scope', default='same staged proof format, baseline versus implicit T1/T2 kernels')
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
out = args.out.resolve()
out.mkdir(exist_ok=False)
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
manifest = {'scope': args.scope,
            'opening_mode': args.opening_mode,
            'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
            'runtime_manifests': {}, 'jobs': []}
executables = {}
for mode, input_manifest in [('reference', args.reference_manifest), ('candidate', args.candidate_manifest)]:
    runtime = out / mode / 'runtime'
    runtime.mkdir(parents=True)
    original = json.loads(input_manifest.read_text())
    libraries = {}
    records = []
    for record in original['libraries']:
        source = Path(record['frozen'])
        assert sha(source) == record['sha256']
        destination = runtime / source.name
        shutil.copy2(source, destination)
        libraries[record['target']] = destination
        records.append(dict(record, frozen=str(destination)))
    executable = out / mode / 'comparison'
    source = root / 'benchmarks/word-chiplets/staged_compare.rs'
    command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native', str(source)]
    for alias, target in [('rcs', 'rcs'), ('parallel', 'experimental_parallel'),
                          ('primitives', 'experimental_primitives'), ('serde_json', 'serde_json'),
                          ('rayon', 'rayon'), ('leanvm_verifier', 'verifier'), ('tracing', 'tracing')]:
        command += ['--extern', f'{alias}={libraries[target]}']
    command += ['-L', f'dependency={runtime}', '-o', str(executable)]
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / mode / 'build.log').write_text(result.stdout)
    assert result.returncode == 0, result.stdout
    executables[mode] = executable
    manifest['runtime_manifests'][mode] = {'original_sha256': sha(input_manifest),
                                         'source_commit': original['source_commit'],
                                         'libraries': records, 'compile': command}
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
for fixture in ['addition', 'equal_few', 'equal_many', 'field_many']:
    for mode in ['reference', 'candidate']:
        command = [str(executables[mode]), fixture, args.opening_mode, str(out / mode / fixture)]
        started = time.monotonic()
        with (out / mode / (fixture + '.log')).open('w') as log:
            child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT, env=environment, preexec_fn=cap)
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        record = {'fixture': fixture, 'mode': mode, 'command': command, 'returncode': child.returncode,
                  'wall_seconds': time.monotonic() - started, 'peak_rss_kib': usage.ru_maxrss}
        manifest['jobs'].append(record)
        (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        print(json.dumps(record), flush=True)
        assert child.returncode == 0, (out / mode / (fixture + '.log')).read_text()
proofs = {}
for fixture in ['addition', 'equal_few', 'equal_many', 'field_many']:
    for salt in range(4):
        reference = out / 'reference' / fixture / f'salt{salt}.proof'
        candidate = out / 'candidate' / fixture / f'salt{salt}.proof'
        assert reference.read_bytes() == candidate.read_bytes(), (fixture, salt)
        proofs[f'{fixture}/{salt}'] = {'bytes': reference.stat().st_size, 'sha256': sha(reference)}
manifest['paired_streams_byte_identical'] = len(proofs)
manifest['proofs'] = proofs
manifest['finished_utc'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
(out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
print(json.dumps({'paired_streams_byte_identical': len(proofs)}))
