#!/usr/bin/env python3
"""Read existing old-RCS witness/count metadata; never compile, execute or prove."""
import argparse
import csv
import hashlib
import json
from pathlib import Path


class Inputs:
    def __init__(self):
        self.files = {}

    def read(self, path):
        raw = path.read_bytes()
        self.files[str(path)] = dict(bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest())
        return raw

    def json(self, path):
        return json.loads(self.read(path))


def metrics(catalogue, counts):
    assert len(counts) == len(catalogue)
    active = []
    buckets = {name: dict(components=0, scalar_rows=0, row_packs=0, padding_lanes=0)
               for name in ['1', '2..7', '8..15', '16..63', '64..255', '256..4095', '4096+']}
    for c, n in zip(catalogue, counts):
        assert isinstance(n, int) and n >= 0
        if not n:
            continue
        g, m = c['boolean_rows'], c['boolean_terms']
        p = g * ((n + 63) // 64)
        row = dict(id=c['id'], name=c['name'], visits=n, boolean_rows=g, boolean_terms=m,
                   source_words_per_visit=c['witness_words'], source_words=n * c['witness_words'],
                   scalar_rows=n * g, nominal_row_packs=p, padding_lanes=64 * p - n * g,
                   weighted_boolean_terms=n * m,
                   send_slots=c['send_slots'], receive_slots=c['receive_slots'])
        active.append(row)
        if g:
            label = '1' if n == 1 else '2..7' if n < 8 else '8..15' if n < 16 else '16..63' if n < 64 else '64..255' if n < 256 else '256..4095' if n < 4096 else '4096+'
            b = buckets[label]
            for key, value in [('components', 1), ('scalar_rows', n * g), ('row_packs', p), ('padding_lanes', row['padding_lanes'])]:
                b[key] += value
    packs = sum(c['nominal_row_packs'] for c in active)
    live = sum(c['scalar_rows'] for c in active)
    cold = [c for c in active if c['visits'] < 64]
    heavy = [c for c in active if c['visits'] >= 64]
    return dict(active_definitions=len(active), active_boolean_definitions=sum(c['boolean_rows'] > 0 for c in active),
                visits=sum(counts), maximum_visits=max(counts, default=0),
                source_words=sum(c['source_words'] for c in active),
                B_source_physical_bits=64 * sum(c['source_words'] for c in active),
                scalar_boolean_rows=live, M_boolean_occurrences=sum(c['weighted_boolean_terms'] for c in active),
                nominal_boolean_row_packs=packs, nominal_boolean_pack_bytes=24 * packs,
                nominal_padding_lanes=64 * packs - live,
                nominal_lane_occupancy=live / (64 * packs) if packs else None,
                cold_boolean_row_packs=sum(c['nominal_row_packs'] for c in cold),
                heavy_boolean_row_packs=sum(c['nominal_row_packs'] for c in heavy),
                cold_pack_share=sum(c['nominal_row_packs'] for c in cold) / packs if packs else None,
                cold_scalar_rows=sum(c['scalar_rows'] for c in cold),
                weighted_packet_slots=sum(c['visits'] * (c['send_slots'] + c['receive_slots']) for c in active),
                buckets=buckets,
                top_pack_contributors=sorted(active, key=lambda c: c['nominal_row_packs'], reverse=True)[:12],
                active_components=active,
                caveat='Nominal G-based capacity, not measured data-dependent zero-row/pack retention, time or peak memory. M is Boolean affine occurrences only; packet/native matrix terms are not silently included.')


def frame_counts(catalogue, frames):
    assert len(catalogue) == len(frames)
    for c, rows in zip(catalogue, frames):
        assert all(len(row) == c['witness_words'] for row in rows), (c['id'], c['name'])
    return [len(rows) for rows in frames]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--artifacts', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    inputs = Inputs()
    base = args.artifacts
    journal = base / 'journal-frontier'
    raw = inputs.read(journal / 'compiled-costs.csv')
    assert hashlib.sha256(raw).hexdigest() == '591581b2915cffa6341c4be2c547fb3a28ed8fa6dd300e1c706cf7ec574302ee'
    rows = list(csv.DictReader(raw.decode().splitlines()))
    assert len(rows) == 897
    current = [dict(id=int(r['id']), name=r['name'], witness_words=int(r['witness_words']),
                    boolean_rows=int(r['boolean_rows']), boolean_terms=int(r['boolean_terms']),
                    send_slots=int(r['sends']), receive_slots=int(r['receives'])) for r in rows]
    assert [c['id'] for c in current] == list(range(897))
    cases = []
    groups = [
        ('retained-plan-report.json', {'success': 'nested-success-frontier-witness.json', 'revert': 'nested-revert-frontier-witness.json'}, 'journal_nested'),
        ('root-create-report.json', {v: f'root-create-{v}-witness.json' for v in ['deploy', 'revert', 'fault']}, 'journal_create'),
        ('repeat-report.json', {'value_transfer': 'repeat-value_transfer-revert-frames.json', 'plain_checkpoint': 'repeat-plain_checkpoint-revert-frames.json'}, 'journal_repeated_revert'),
    ]
    for report_file, frame_files, group in groups:
        for case in inputs.json(journal / report_file):
            label, report = case['label'], case['report']
            artifact = inputs.json(journal / frame_files[label])
            frames = artifact['frames'] if isinstance(artifact, dict) else artifact
            counts = frame_counts(current, frames)
            assert {c['name']: n for c, n in zip(current, counts) if n} == report['component_visits']
            result = metrics(current, counts)
            result['reported_message_side_work'] = {key: report[key] for key in ['native_rows', 'port_words', 'keccak_permutations', 'wide_integer_products']}
            assert result['scalar_boolean_rows'] == report['boolean_rows']
            assert result['M_boolean_occurrences'] == report['boolean_terms']
            assert result['source_words'] == report['witness_words']
            cases.append(dict(label=f'{group}/{label}', category='constructed_admitted_message_current_897',
                              source_component_count=897, counts=counts, metrics=result,
                              provenance=dict(report=str(journal / report_file), frames=str(journal / frame_files[label]),
                                              source_overlay=inputs.json(journal / 'overlay-manifest.json')['overlay_sha256'],
                                              proof_scope='retained validated execution witness; no new proof run or signed transaction/block claim')))
    data = inputs.json(base / 'storage-matched-gas-analysis/catalogue.json')
    assert inputs.files[str(base / 'storage-matched-gas-analysis/catalogue.json')]['sha256'] == '01be9bdd96feba102802de5ed140c480ce93498cb955c7990b2ceedfaf1d1ee7'
    assert data['source_components'] == 985 and len(data['components']) == 998
    catalogue = data['components']
    assert all(max(c['bit_channel_widths']) == c['boolean_rows'] for c in catalogue)
    storage = base / 'storage-access-controls'
    manifest = inputs.json(storage / 'manifest.json')
    frozen = inputs.json(storage / 'frozen-provenance.json')
    assert frozen['all_twelve_maintained_harness_validations_pass'] and frozen['no_proofs_generated']
    assert manifest['source_components'] == 985 and frozen['source_components'] == 985
    for specification in manifest['cases']:
        label = specification['label']
        artifact = inputs.json(Path(specification['witness']))
        counts = frame_counts(catalogue[:985], artifact['frames'])
        metadata = inputs.json(storage / f'{label}.metadata.json')
        result = metrics(catalogue[:985], counts)
        result['reported_message_side_work'] = {key: metadata['report'][key] for key in ['native_rows', 'port_words', 'keccak_permutations', 'wide_integer_products']}
        assert result['scalar_boolean_rows'] == metadata['report']['boolean_rows']
        assert result['M_boolean_occurrences'] == metadata['report']['boolean_terms']
        cases.append(dict(label=label, category='constructed_storage_control_unscaled_985',
                          source_component_count=985, counts=counts, metrics=result,
                          provenance=dict(frames=specification['witness'], metadata=str(storage / f'{label}.metadata.json'),
                                          original_program_id=manifest['program_id'],
                                          proof_scope='existing maintained harness validation; provenance explicitly says no proofs generated in this fixture stage')))
    directories = [
        (base / 'storage-control-harness/nested-functional-proofs', ['nested-success', 'nested-revert'], 'constructed_admitted_message_old_985_plus_bridge'),
        (base / 'storage-matched-gas-measured', ['original_x512', 'storage_32_sload_x448', 'storage_32_sstore_x188', 'storage_4096_sload_x448', 'storage_4096_sstore_x188'], 'synthetic_repeated_closed_workload_NOT_block'),
    ]
    for directory, labels, category in directories:
        report = inputs.json(directory / 'report.json')
        assert report['manifest']['program_id'] == manifest['program_id']
        for label in labels:
            statement = inputs.json(directory / f'{label}-statement.json')
            assert len(statement['counts']) == 998
            assert any(r['label'] == label and r['accepted'] for r in report['runs'])
            counts = statement['counts']
            cases.append(dict(label=label, category=category, source_component_count=985, counts=counts,
                              metrics=metrics(catalogue, counts), source_only_metrics=metrics(catalogue[:985], counts[:985]),
                              provenance=dict(statement=str(directory / f'{label}-statement.json'), report=str(directory / 'report.json'),
                                              original_program_id=manifest['program_id'],
                                              proof_scope='existing accepted complete proofs; no new proof run', report_scope=report['scope'])))
    corpus = inputs.json(base / 'real-transactions/pinned-v1/inventory.json')
    real_data = [dict(source=r.get('source'), block=r.get('block'), transaction_hash=r.get('hash'),
                      opcode_steps=sum((r.get('opcode_visits') or {}).values()) if r.get('opcode_visits') is not None else None,
                      full_replay_status_as_recorded_in_historical_inventory=r.get('full_replay_status'),
                      status_is_not_a_current_old_RCS_opcode_coverage_audit=True,
                      old_RCS_component_counts_available_in_this_inventory=False) for r in corpus]
    # Check historical frozen evidence for every consumed file represented there.
    journal_frozen = inputs.json(journal / 'artifact-manifest.json')
    for name, record in journal_frozen.items():
        actual = inputs.files.get(str(journal / name))
        if actual is not None:
            assert actual['sha256'] == record['sha256'] and actual['bytes'] == record['bytes'], name
    for record in frozen['frozen_files']:
        actual = inputs.files.get(record['path'])
        if actual is not None:
            assert actual['sha256'] == record['sha256'] and actual['bytes'] == record['bytes'], record['path']
    # This scenario changes counts only. It creates no witness or authenticated batch.
    counts = cases[0]['counts']
    scenarios = [dict(repetitions=k, hypothetical_only=True,
                      note='Arithmetic replication of one existing count vector, not a transaction batch, block or proof prediction',
                      metrics=metrics(current, [k * n for n in counts])) for k in [1, 4, 16, 64]]
    result = dict(scope=__doc__, no_native_execution=True, no_compiler=True, no_proofs=True,
                  inputs=inputs.files, cases=cases, real_corpus_inventory=real_data,
                  arithmetic_only_identical_count_replication=scenarios,
                  metric_definition=dict(P='sum_i G_i ceil(n_i/64)', scalar_rows='sum_i G_i n_i',
                                         occupancy='scalar_rows/(64P)', B='64 sum_i physical_source_words_i n_i',
                                         M='sum_i Boolean_affine_occurrences_i n_i; excludes unknown packet/native matrix terms'),
                  limitations=['No actual signed full-block RCS visit vector was found in the inspected inventory.',
                               'Nominal padding is not measured zero-elision retention or a speedup ratio.',
                               'Source B excludes donor-generated Keccak midpoint words and proof auxiliaries.',
                               'Catalogue generation/proof dates differ; each case keeps its own source catalogue and IDs.'])
    args.output.mkdir(parents=True, exist_ok=False)
    (args.output / 'analysis.json').write_text(json.dumps(result, indent=2) + '\n')
    summary = []
    for case in cases:
        m = case.get('source_only_metrics', case['metrics'])
        summary.append(dict(label=case['label'], category=case['category'], active=m['active_definitions'],
                            active_boolean=m['active_boolean_definitions'], maximum_visits=m['maximum_visits'],
                            scalar_rows=m['scalar_boolean_rows'], row_packs=m['nominal_boolean_row_packs'],
                            occupancy=m['nominal_lane_occupancy'], cold_pack_share=m['cold_pack_share'],
                            B=m['B_source_physical_bits'], M_boolean=m['M_boolean_occurrences']))
    (args.output / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(summary, indent=2))


if __name__ == '__main__':
    main()
