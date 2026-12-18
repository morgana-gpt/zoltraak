#!/usr/bin/env python3
"""Check keyed native bypass using the already frozen candidate Cargo libraries."""
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
original = json.loads((base / 'manifest.json').read_text())
candidate = next(run for run in original['runs'] if run['mode'] == 'candidate')
out = base / 'native-bypass'
out.mkdir(exist_ok=False)
for record in candidate['libraries']:
    assert hashlib.sha256(Path(record['frozen']).read_bytes()).hexdigest() == record['sha256']
libraries = {r['target']: r['frozen'] for r in candidate['libraries']}
runtime = Path(libraries['rcs']).parent
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
records = []
for name, source in [('families', 'native_bypass_check.rs'),
                     ('transport', 'native_bypass_transport_check.rs')]:
    command = ['rustc', '--edition', '2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               'benchmarks/word-chiplets/' + source]
    for alias, target in [('rcs', 'rcs'), ('primitives', 'experimental_primitives'),
                          ('parallel', 'experimental_parallel'), ('serde_json', 'serde_json'),
                          ('rayon', 'rayon'), ('leanvm_verifier', 'verifier'), ('tracing', 'tracing')]:
        command += ['--extern', f'{alias}={libraries[target]}']
    executable = out / name
    command += ['-L', f'dependency={runtime}', '-o', str(executable)]
    build = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / (name + '-build.log')).write_text(build.stdout)
    assert build.returncode == 0, build.stdout
    execute = [str(executable), str(out / (name + '-result'))]
    with (out / (name + '-run.log')).open('w') as log:
        child = subprocess.Popen(execute, env=environment, preexec_fn=cap, stdout=log, stderr=subprocess.STDOUT)
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    records.append({'name': name, 'compile': command, 'run': execute,
                    'returncode': child.returncode, 'peak_rss_kib': usage.ru_maxrss})
    (out / 'manifest.json').write_text(json.dumps({'scope': 'complete keyed native-bypass and transport controls; no timing claim',
        'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
        'libraries': candidate['libraries'], 'runs': records}, indent=2) + '\n')
    assert child.returncode == 0, (out / (name + '-run.log')).read_text()
    report = json.loads((out / (name + '-result') / 'report.json').read_text())
    print(json.dumps({k: v for k, v in report.items() if k != 'records'}), flush=True)
