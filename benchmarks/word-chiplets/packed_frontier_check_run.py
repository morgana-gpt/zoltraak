#!/usr/bin/env python3
"""Check complete long-selector transport proofs against two frozen runtimes."""
from pathlib import Path
import hashlib
import json
import os
import resource
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
out = base / 'long-selectors'
out.mkdir(exist_ok=False)
original = json.loads((base / 'manifest.json').read_text())
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
records = []
for run in original['runs']:
    mode = run['mode']
    for record in run['libraries']:
        assert hashlib.sha256(Path(record['frozen']).read_bytes()).hexdigest() == record['sha256']
    libraries = {record['target']: record['frozen'] for record in run['libraries']}
    runtime = Path(libraries['rcs']).parent
    command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               'benchmarks/word-chiplets/packed_frontier_check.rs']
    if mode == 'candidate' or '--current-api' in sys.argv[2:]:
        command += ['--cfg', 'packed_first_api']
    for alias, target in [('rcs', 'rcs'), ('primitives', 'experimental_primitives'),
                          ('parallel', 'experimental_parallel'), ('serde_json', 'serde_json'),
                          ('rayon', 'rayon'), ('leanvm_verifier', 'verifier')]:
        command += ['--extern', f'{alias}={libraries[target]}']
    executable = out / mode
    command += ['-L', f'dependency={runtime}', '-o', str(executable)]
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / f'{mode}-build.log').write_text(result.stdout)
    assert result.returncode == 0, result.stdout
    execute = [str(executable), str(out / f'{mode}-result')]
    result = subprocess.run(execute, env=environment, preexec_fn=cap,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / f'{mode}-run.log').write_text(result.stdout)
    assert result.returncode == 0, result.stdout
    records.append({'mode': mode, 'compile': command, 'run': execute, 'returncode': result.returncode})
proofs = sorted((out / 'reference-result').glob('*.proof'))
for path in proofs:
    assert path.read_bytes() == (out / 'candidate-result' / path.name).read_bytes(), path.name
manifest = {'scope': 'complete transport-only long-original-Phi-selector controls; no opcode relation',
            'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
            'runs': records, 'paired_streams_byte_identical': len(proofs),
            'proof_sha256': {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in proofs}}
(out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
print(json.dumps({'extra_valid_transport_proofs_per_library': len(proofs),
                  'paired_streams_byte_identical': len(proofs)}))
