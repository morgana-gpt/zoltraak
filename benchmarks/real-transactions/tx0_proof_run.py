#!/usr/bin/env python3
"""Bounded complete proof of the closed actual tx0 message, old single tiling/Rs64."""
import argparse
import json
from pathlib import Path
import signal
import subprocess

from tx29_message_run import ROOT, SOURCE_SHA, digest, interrupted, run

CORE_SOURCE = '40975fb1eab0be883f924073c25b926482462bd1'
BOUNDARIES_SHA = '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'source', 'boundaries', 'generation-manifest',
                 'witness', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    assert digest(args.source) == SOURCE_SHA
    assert digest(args.boundaries) == BOUNDARIES_SHA
    generation = json.loads(args.generation_manifest.read_bytes())
    assert generation['completed'] and generation['closed_message']
    witness_sha = digest(args.witness)
    assert witness_sha == generation['outputs_sha256']['fragment/message-witness.json']
    runtime = json.loads(args.runtime_manifest.read_bytes())
    assert runtime['completed'] and runtime['source_commit'] == CORE_SOURCE
    flags = runtime['compiler_environment']
    assert 'pclmulqdq' in flags['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
    assert 'target-cpu=native' in flags['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS']
    for path, expected in runtime['source_sha256'].items():
        assert digest(ROOT / path) == expected, path
    libraries = {}
    for record in runtime['libraries']:
        assert digest(record['frozen']) == record['sha256'], record['target']
        if record['target'] in ALIASES.values():
            assert record['target'] not in libraries
            libraries[record['target']] = Path(record['frozen'])
    assert set(libraries) == set(ALIASES.values())
    driver = ROOT / 'benchmarks/real-transactions/tx0_message_proof.rs'
    source_files = [driver, ROOT / 'benchmarks/real-transactions/tx0_message_claim.rs',
                    Path(__file__), ROOT / 'benchmarks/real-transactions/tx29_message_run.py']
    output.mkdir(parents=True)
    executable = output / 'tx0-message-proof'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, compiled_source=CORE_SOURCE,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        runtime_manifest_sha256=digest(args.runtime_manifest),
        generation_manifest_sha256=digest(args.generation_manifest),
        witness_generation_source=generation['driver_source_commit'],
        source_files={str(path.resolve().relative_to(ROOT)): digest(path) for path in source_files},
        source_sha256=SOURCE_SHA, boundaries_sha256=BOUNDARIES_SHA, witness_sha256=witness_sha,
        compile_command=command, workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        driver_only_compilation=True, no_backend_rebuild=True, runs=[])
    phases = [('compile_driver', command), ('complete_message_proof', [str(executable),
        str(args.source), str(args.boundaries), str(args.witness), str(output / 'proof')])]
    for phase, cmd in phases:
        with (output / f'{phase}.log').open('w') as log:
            status, rss = run(cmd, log)
        manifest['runs'].append(dict(phase=phase, returncode=status, peak_rss_kib=rss))
        if executable.exists():
            manifest['executable_sha256'] = digest(executable)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if status:
            raise RuntimeError((output / f'{phase}.log').read_text())
    manifest['outputs_sha256'] = {str(path.relative_to(output)): digest(path)
                                  for path in (output / 'proof').iterdir()}
    manifest['completed'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output), actual_message_proof=True,
                          full_transaction_proof=False, full_block_proof=False)))


if __name__ == '__main__':
    main()
