#!/usr/bin/env python3
"""One bounded actual-message Rs64 proof gate, including an all-local-valid forgery."""
import argparse
import json
from pathlib import Path
import signal
import subprocess

from tx29_message_run import ROOT, INPUT_SHA, SOURCE_SHA, digest, interrupted, run

WITNESS_SHA = 'c71fa95ef28e844569de526302e34ff15a27783e95ae5af6be3d9384e7ac981a'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'source', 'input', 'witness', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--compiled-source', required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    assert digest(args.source) == SOURCE_SHA and digest(args.input) == INPUT_SHA and digest(args.witness) == WITNESS_SHA
    runtime = json.loads(args.runtime_manifest.read_bytes())
    assert runtime['completed'] and runtime['source_commit'] == args.compiled_source
    assert args.compiled_source != '74f7da4fa67f2c29d69c0b5fbdc71f8851c16675'
    for path, expected in runtime['source_sha256'].items():
        assert digest(ROOT / path) == expected, path
    libraries = {}
    for record in runtime['libraries']:
        assert digest(record['frozen']) == record['sha256'], record['target']
        if record['target'] in ALIASES.values():
            assert record['target'] not in libraries
            libraries[record['target']] = Path(record['frozen'])
    assert set(libraries) == set(ALIASES.values())
    output.mkdir(parents=True)
    executable = output / 'tx29-message-proof'
    driver = ROOT / 'benchmarks/real-transactions/tx29_message_proof.rs'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(scope=__doc__, compiled_source=args.compiled_source,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        runtime_manifest_sha256=digest(args.runtime_manifest), driver_sha256=digest(driver), runner_sha256=digest(__file__),
        source_sha256=SOURCE_SHA, input_sha256=INPUT_SHA, witness_sha256=WITNESS_SHA,
        compile_command=command, workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        driver_only_compilation=True, runs=[])
    phases = [('compile_driver', command), ('complete_proof_gate', [str(executable),
        str(args.source), str(args.input), str(args.witness), str(output / 'proof')])]
    for phase, cmd in phases:
        with (output / f'{phase}.log').open('w') as log:
            status, rss = run(cmd, log)
        manifest['runs'].append(dict(phase=phase, returncode=status, peak_rss_kib=rss))
        if executable.exists():
            manifest['executable_sha256'] = digest(executable)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if status:
            raise RuntimeError((output / f'{phase}.log').read_text())
    manifest['outputs_sha256'] = {str(path.relative_to(output)): digest(path) for path in (output / 'proof').iterdir()}
    manifest['completed'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output), actual_message_proof=True, full_block_proof=False)))


if __name__ == '__main__':
    main()
