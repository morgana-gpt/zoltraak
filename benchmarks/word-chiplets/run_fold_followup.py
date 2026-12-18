#!/usr/bin/env python3
"""Balanced process-block follow-up using already frozen native executables.

Each CLI owns its worker pool and internally warms one salt before four
measured salts. The frozen CLI has no attached request mode. This controller
therefore balances whole processes, rather than claiming cross-version warm
attached workers. It never rebuilds or changes a proof implementation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import statistics
import subprocess
import sys


def sha(path):
    h = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


def load_runtime(path, version):
    manifest = json.loads(path.read_text())
    env = manifest['compiler_environment']
    assert env['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS'] == '-C\x1ftarget-cpu=native'
    assert 'pclmulqdq' in env['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
    assert env['EVM_PROOF_PROFILE'] == 'release'
    assert env['EVM_PROOF_OPT_LEVEL'] == '3'
    if 'executable' in manifest:
        executable = Path(manifest['executable'])
        expected = manifest['executable_sha256']
    else:
        record = manifest['executables']['local-quadratic-compare']
        executable, expected = Path(record['frozen']), record['sha256']
    assert sha(executable) == expected
    for library in manifest['libraries']:
        assert sha(library['frozen']) == library['sha256'], library['frozen']
    return {'version': version, 'manifest': str(path), 'manifest_sha256': sha(path),
            'source_commit': manifest['source_commit'], 'executable': str(executable),
            'executable_sha256': expected, 'compiler_environment': env,
            'libraries': manifest['libraries']}


def stats(values):
    return {'median_ms': statistics.median(values), 'min_ms': min(values),
            'max_ms': max(values), 'samples_ms': values}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('baseline', type=Path)
    parser.add_argument('candidate', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--count', type=int, default=1 << 20)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    runtimes = {version: load_runtime(path, version) for version, path in
                [('baseline', args.baseline), ('candidate', args.candidate)]}
    assert runtimes['baseline']['compiler_environment'] == runtimes['candidate']['compiler_environment']
    # Identical field, transcript and parallel implementations, not only
    # matching public package names or the same nominal security parameters.
    for target in ['experimental_primitives', 'experimental_parallel', 'fiat_shamir_prover', 'verifier']:
        records = [[x for x in runtime['libraries'] if x['target'] == target]
                   for runtime in runtimes.values()]
        assert all(len(x) == 1 for x in records)
        assert records[0][0]['package_id'] == records[1][0]['package_id']
        assert records[0][0]['sha256'] == records[1][0]['sha256']
    schedule = [('baseline', 0), ('candidate', 0), ('candidate', 1), ('baseline', 1)]
    manifest = {'runtimes': runtimes, 'schedule': schedule, 'count': args.count,
                'worker_boundary': 'one warmup and four measured salts per process; no attached cross-version request mode',
                'active_native_requests_at_once': 1, 'workers': {'native': 4, 'rayon': 4},
                'allocator': 'System', 'environment': {'RAYON_NUM_THREADS': '4'},
                'controller_sha256': sha(__file__)}
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    process_records, all_samples = [], []
    env = dict(os.environ, RAYON_NUM_THREADS='4')
    for ordinal, (version, pair) in enumerate(schedule):
        name = f'{ordinal}-{version}-pair{pair}'
        output = args.output / name
        command = [runtimes[version]['executable'], str(output), str(args.count)]
        record = {'ordinal': ordinal, 'version': version, 'pair': pair, 'command': command}
        with (args.output / f'{name}.stdout').open('w') as stdout, (args.output / f'{name}.stderr').open('w') as stderr:
            process = subprocess.Popen(command, env=env, stdout=stdout, stderr=stderr)
            record['pid'] = process.pid
            print(json.dumps({'event': 'start', **record}), flush=True)
            try:
                status = process.wait()
            except BaseException:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                raise
            record.update(exit_code=status, reaped=True)
            assert status == 0, record
        metadata = json.loads((output / 'metadata.json').read_text())
        assert metadata['workers'] == {'native': 4, 'rayon': 4}
        assert metadata['allocator'] == 'System'
        record['metadata'] = metadata
        record['controls'] = json.loads((output / 'controls.json').read_text())
        assert sum(len(x['rejecting_controls']) for x in record['controls']) == 26
        assert not any('refused by producer' in control for suite in record['controls']
                       for control in suite['rejecting_controls'])
        record['proofs'] = {path.name: sha(path) for path in sorted((output / 'proofs').glob('*.proof'))}
        assert len(record['proofs']) == 20
        samples = json.loads((output / 'samples.json').read_text())
        assert len(samples) == 20 and all(x['accepted'] for x in samples)
        for sample in samples:
            sample.update(version=version, process_ordinal=ordinal, pair=pair)
        all_samples.extend(samples)
        process_records.append(record)
        print(json.dumps({'event': 'complete', 'ordinal': ordinal, 'pid': record['pid'], 'reaped': True}), flush=True)
        (args.output / 'processes.json').write_text(json.dumps(process_records, indent=2) + '\n')
    for pair in range(2):
        records = [x for x in process_records if x['pair'] == pair]
        assert records[0]['proofs'] == records[1]['proofs']
        for relation in ['and', 'add']:
            for mode in ['old', 'word']:
                for salt in range(5):
                    points = [x for x in all_samples if x['pair'] == pair and x['relation'] == relation
                              and x['mode'] == mode and x['salt'] == salt]
                    assert len(points) == 2
                    assert points[0]['source_data_keccak256'] == points[1]['source_data_keccak256']
                    assert points[0]['word_ports_keccak256'] == points[1]['word_ports_keccak256']
    retained = args.baseline.parent / 'measured' / 'proofs'
    historical = {path.name: sha(path) for path in retained.glob('*.proof')}
    assert len(historical) == 20
    assert all(record['proofs'] == historical for record in process_records)
    summary = {}
    for relation in ['and', 'add']:
        summary[relation] = {}
        for version in runtimes:
            summary[relation][version] = {}
            for mode in ['old', 'word']:
                samples = [x for x in all_samples if x['relation'] == relation and x['version'] == version
                           and x['mode'] == mode and not x['warmup']]
                assert len(samples) == 8
                names = (['Isolated old RS64 message', 'Isolated old RS64 field fold', 'Isolated old cubic sumcheck']
                         if mode == 'old' else ['Word AND RS64 message', 'Word AND RS64 field fold',
                                               'Word factored cubic product sumcheck'])
                arithmetic = 'Isolated old Boolean RS64 arithmetic' if mode == 'old' else 'Word Boolean RS64 arithmetic'
                summary[relation][version][mode] = {
                    'matched_kernel_sum': stats([sum(x['spans'][k][1] for k in names) for x in samples]),
                    'arithmetic_wrapper': stats([x['spans'][arithmetic][1] for x in samples]),
                    'complete_local': stats([x['local_prove_ms'] for x in samples]),
                    'field_fold': stats([x['spans'][names[1]][1] for x in samples]),
                    'stage_medians_ms': {name: statistics.median(x['spans'][name][1] for x in samples)
                                         for name in samples[0]['spans']}}
    report = {'manifest': manifest, 'processes': process_records, 'summary': summary, 'samples': all_samples,
              'proof_hashes_identical_between_versions_and_historical_baseline': True,
              'data_hashes_identical_between_versions': True,
              'scope': 'conditional local proofs only; no full-prover speedup extrapolation',
              'validation': {'sample_proofs_accepted': 80, 'additional_positive_control_proofs': 16,
                             'rejecting_controls': 104, 'emitted_false_proofs_rejected': 24,
                             'separate_invalid_relation_scan_guards': 8},
              'files': [{'path': str(path.relative_to(args.output)), 'sha256': sha(path)}
                        for path in sorted(args.output.rglob('*')) if path.is_file()]}
    (args.output / 'report.json').write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    def interrupted(signum, frame):
        raise KeyboardInterrupt(f'signal {signum}')
    signal.signal(signal.SIGTERM, interrupted)
    main()
