#!/usr/bin/env python3
"""Check implicit T1 against exact frozen staged proof streams; no timing claim."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('out', type=Path)
parser.add_argument('--reference-manifest', required=True, type=Path)
parser.add_argument('--candidate-cargo-json', required=True, type=Path)
parser.add_argument('--legacy-proofs', required=True, type=Path)
parser.add_argument('--large-staged-proofs', required=True, type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
out = args.out.resolve()
out.mkdir(exist_ok=False)
reference = json.loads(args.reference_manifest.read_text())
artifacts = [json.loads(line) for line in args.candidate_cargo_json.read_text().splitlines()]
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
manifest = {'scope': 'exact T1 polynomial/full-proof byte equality, not benchmark medians',
            'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
            'reference_manifest_sha256': sha(args.reference_manifest), 'runs': []}
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
for mode in ['reference', 'candidate']:
    runtime = out / mode / 'runtime'
    runtime.mkdir(parents=True)
    records = reference['libraries'] if mode == 'reference' else [
        {'target': artifact['target']['name'], 'package_id': artifact['package_id'],
         'frozen': path, 'sha256': sha(Path(path))}
        for artifact in artifacts if artifact.get('reason') == 'compiler-artifact'
        for path in artifact['filenames'] if path.endswith(('.rlib', '.so'))]
    libraries = {}
    copied = []
    for record in records:
        source = Path(record['frozen'])
        assert sha(source) == record['sha256']
        destination = runtime / source.name
        shutil.copy2(source, destination)
        libraries[record['target']] = destination
        copied.append(dict(record, frozen=str(destination)))
    executable = out / mode / 'check'
    source = root / 'benchmarks/word-chiplets/staged_check.rs'
    command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native', str(source)]
    for alias, target in [('rcs', 'rcs'), ('parallel', 'experimental_parallel'),
                          ('primitives', 'experimental_primitives'), ('serde_json', 'serde_json'),
                          ('rayon', 'rayon'), ('leanvm_verifier', 'verifier'), ('tracing', 'tracing')]:
        command += ['--extern', f'{alias}={libraries[target]}']
    command += ['-L', f'dependency={runtime}', '-o', str(executable)]
    build = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / mode / 'build.log').write_text(build.stdout)
    assert build.returncode == 0, build.stdout
    run = [str(executable), str(out / mode / 'result'), str(args.legacy_proofs.resolve())]
    if mode == 'candidate':
        run.append(str(args.large_staged_proofs.resolve()))
    with (out / mode / 'run.log').open('w') as log:
        child = subprocess.Popen(run, env=environment, preexec_fn=cap, stdout=log, stderr=subprocess.STDOUT)
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    manifest['runs'].append({'mode': mode, 'libraries': copied, 'compile': command, 'run': run,
                             'returncode': child.returncode, 'peak_rss_kib': usage.ru_maxrss})
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    assert child.returncode == 0, (out / mode / 'run.log').read_text()
proofs = sorted((out / 'reference/result').glob('*.proof'))
for path in proofs:
    assert path.read_bytes() == (out / 'candidate/result' / path.name).read_bytes(), path.name
manifest['short_staged_streams_byte_identical'] = len(proofs)
manifest['proof_sha256'] = {path.name: sha(path) for path in proofs}
manifest['finished_utc'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
(out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
print(json.dumps({'short_staged_byte_identical': len(proofs), 'large_retained_byte_identical': 4}))
