#!/usr/bin/env python3
"""Bounded indexed witness regression for the historical Shanghai pilot; not Osaka."""
import argparse
import json
from pathlib import Path
import signal
import subprocess

from tx29_message_run import ROOT, SOURCE_SHA, digest, interrupted, run

CORE_SOURCE = '40975fb1eab0be883f924073c25b926482462bd1'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'source', 'bundle', 'facts', 'boundaries',
                 'host-trace', 'resources', 'input-manifest', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--trie-inputs', type=Path, required=True)
    parser.add_argument('--source-manifest', type=Path)
    parser.add_argument('--transaction-index', type=int, required=True)
    parser.add_argument('--initial-owner', type=int, required=True)
    parser.add_argument('--require-closed-message', action='store_true')
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    source_sha = digest(args.source)
    if args.source_manifest:
        exported = json.loads(args.source_manifest.read_bytes())
        assert exported['completed'] and exported['base_sha256'] == SOURCE_SHA
        assert exported['same_names_order_and_abi'] and exported['raw_components'] == 855
        assert exported['changed_components'] == [{'id': 301, 'name': 'call_resolve_target'}]
        assert source_sha == exported['output_sha256']
    else:
        assert source_sha == SOURCE_SHA
    extracted = json.loads(args.input_manifest.read_bytes())
    assert 0 <= args.transaction_index < 30 and 0 < args.initial_owner < 2**32
    assert extracted['transaction_index'] == args.transaction_index
    assert extracted['output_sha256'] == digest(args.trie_inputs)
    runtime = json.loads(args.runtime_manifest.read_bytes())
    assert runtime['completed'] and runtime['source_commit'] == CORE_SOURCE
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
    executable = output / 'indexed-message-prefix'
    driver = ROOT / 'benchmarks/real-transactions/tx0_entry_prefix.rs'
    helper = ROOT / 'benchmarks/real-transactions/tx0_root_prelude.rs'
    gatherer = ROOT / 'benchmarks/real-transactions/component_inputs.rs'
    hash_helper = ROOT / 'benchmarks/real-transactions/tx0_hash_fragment.rs'
    journal_helper = ROOT / 'benchmarks/real-transactions/tx0_journal_declarations.rs'
    copy_helper = ROOT / 'benchmarks/real-transactions/tx0_copy_fragment.rs'
    return_helper = ROOT / 'benchmarks/real-transactions/tx0_return_fragment.rs'
    exp_helper = ROOT / 'benchmarks/real-transactions/tx0_exp_power_two.rs'
    root_helper = ROOT / 'benchmarks/real-transactions/tx0_root_completion.rs'
    claim_helper = ROOT / 'benchmarks/real-transactions/tx0_message_claim.rs'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    inputs = [args.source, args.bundle, args.facts, args.boundaries, args.host_trace, args.resources]
    all_inputs = inputs + ([args.trie_inputs] if args.trie_inputs else [])
    generation = [str(executable), '--source-sha256', source_sha,
                  '--indexed', str(args.transaction_index),
                  str(args.initial_owner), *map(str, inputs), str(output / 'fragment')]
    if args.trie_inputs:
        generation.append(str(args.trie_inputs))
    manifest = dict(scope=__doc__, compiled_source=CORE_SOURCE,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        runtime_manifest_sha256=digest(args.runtime_manifest),
        source_files={str(path.relative_to(ROOT)): digest(path) for path in (driver, helper, gatherer, hash_helper, journal_helper, copy_helper, return_helper, exp_helper, root_helper, claim_helper, Path(__file__),
                      ROOT / 'benchmarks/real-transactions/tx29_message_run.py',
                      ROOT / 'benchmarks/real-transactions/message_root_prelude.rs',
                      ROOT / 'benchmarks/real-transactions/message_claim.rs',
                      ROOT / 'benchmarks/real-transactions/message_empty_transfer.rs')},
        inputs=[dict(path=str(path.resolve()), sha256=digest(path)) for path in all_inputs],
        checked_trie_inputs=bool(args.trie_inputs), transaction_index=args.transaction_index,
        initial_owner=args.initial_owner, input_manifest_sha256=digest(args.input_manifest),
        source_sha256=source_sha,
        source_export_manifest_sha256=digest(args.source_manifest) if args.source_manifest else None,
        require_closed_message=args.require_closed_message,
        libraries=runtime['libraries'], compile_command=command,
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        driver_only_compilation=True, no_proof=True, runs=[])
    phases = [('compile_driver', command), ('generate_actual_entry', generation)]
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
                                  for path in (output / 'fragment').iterdir()}
    report = json.loads((output / 'fragment/report.json').read_bytes())
    manifest['closed_message'] = report['closed_message'] is True
    if args.require_closed_message and not manifest['closed_message']:
        manifest['completed'] = False
        manifest['failure'] = 'Actual execution did not close the typed message witness'
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        raise RuntimeError(manifest['failure'])
    manifest['completed'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output),
                         closed_message=manifest['closed_message'], no_proof=True)))


if __name__ == '__main__':
    main()
