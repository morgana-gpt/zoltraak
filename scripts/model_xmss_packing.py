#!/usr/bin/env python3
"""Public-count model for the frozen protocol-14 single-layer fixture family.

This does not generate proofs or predict timings. Its measured inputs are the
component counts/widths emitted by examples/xmss_packing.rs; entry and batch_done
are the two global visits. All other visits scale for this fixed-fixture family.
"""
import argparse
import csv
import json
import re
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--sample', type=Path, default=Path('.local/airbender/dense-44.json'))
parser.add_argument('--minimum-sample', type=Path, default=Path('.local/airbender/dense-1.json'))
parser.add_argument('--through', type=int, default=1500)
parser.add_argument('--output', type=Path, default=Path('.local/airbender/public-count-model'))
args = parser.parse_args()
sample = json.loads(args.sample.read_text())
minimum = json.loads(args.minimum_sample.read_text())
assert sample['protocol_version'] == minimum['protocol_version'] == 14
assert sample['program_id'] == minimum['program_id']
assert minimum['compact_word_log'] < minimum['pcs_stack_log']
assert len(sample['component_counts']) == len(sample['component_frame_words']) == 20
count = sample['count']
widths = sample['component_frame_words']
counts = sample['component_counts']
assert counts[0] == counts[2] == 1
fixed = widths[0] + widths[2]
per_signature = sum(width * visits // count for i, (width, visits) in enumerate(zip(widths, counts))
                    if i not in (0, 2)) + 25 * sample['keccak_instances'] // count
assert all(visits % count == 0 for i, visits in enumerate(counts) if i not in (0, 2))
assert sample['live_words'] == fixed + per_signature * count
assert minimum['live_words'] == fixed + per_signature * minimum['count']
keccak_per_signature = sample['keccak_instances'] // count
budget_per_signature = sample['public_sparse_budget'] // count
assert (keccak_per_signature, budget_per_signature) == (100, 92)
lane_words = sample['written_words'] // sample['written_whir_lanes']
assert lane_words > 0 and lane_words & (lane_words - 1) == 0
folding_factor = sample['pcs_stack_log'] - (lane_words.bit_length() - 1)
minimum_log = minimum['pcs_stack_log']

def log_size(words):
    return (max(words, 1) - 1).bit_length()

def selection(population, budget):
    selected = 0
    for bits in range(population.bit_length() - 1, -1, -1):
        block = 1 << bits
        if population & block and block <= budget:
            selected += block
            budget -= block
    return selected

def point(n):
    population = keccak_per_signature * n
    budget = budget_per_signature * n
    selected = selection(population, budget)
    dense = fixed + per_signature * n
    sparse = dense - 13 * selected
    row = dict(count=n, keccak_instances=population, public_sparse_budget=budget,
               selected_sparse_instances=selected, keccak_instance_domain=1 << log_size(population),
               dense_live_words=dense, sparse_live_words=sparse)
    for layout, words in [('dense', dense), ('sparse', sparse)]:
        stack_log = max(minimum_log, log_size(words))
        lane = 1 << (stack_log - folding_factor)
        written = ((max(words, 1) + lane - 1) // lane) * lane
        row.update({f'{layout}_pcs_stack_log': stack_log,
                    f'{layout}_pcs_domain_words': 1 << stack_log,
                    f'{layout}_written_words': written,
                    f'{layout}_written_whir_lanes': written // lane})
    return row

rows = [point(n) for n in range(1, args.through + 1)]
checked = []
for path in sorted(args.sample.parent.glob('*.json')):
    match = re.fullmatch(r'(dense|sparse)-(\d+)\.json', path.name)
    if not match or not path.stat().st_size:
        continue
    measured = json.loads(path.read_text())
    assert measured['verified'] and measured['program_id'] == sample['program_id']
    layout, n = match[1], int(match[2])
    model = point(n)
    for measured_key, model_key in [('live_words', 'live_words'), ('written_words', 'written_words'),
                                    ('pcs_stack_log', 'pcs_stack_log'), ('written_whir_lanes', 'written_whir_lanes')]:
        assert measured[measured_key] == model[f'{layout}_{model_key}'], (path, measured_key)
    checked.append(path.name)
intervals = []
for row in rows:
    if row['sparse_pcs_stack_log'] < row['dense_pcs_stack_log']:
        if intervals and intervals[-1][1] + 1 == row['count']:
            intervals[-1][1] = row['count']
        else:
            intervals.append([row['count'], row['count']])
args.output.parent.mkdir(parents=True, exist_ok=True)
with args.output.with_suffix('.csv').open('w', newline='') as stream:
    writer = csv.DictWriter(stream, fieldnames=list(rows[0]), lineterminator='\n')
    writer.writeheader()
    writer.writerows(rows)
summary = dict(scope='model only; frozen protocol14 single-layer XMSS fixture family; not EVM',
               program_id=sample['program_id'], fixed_words=fixed,
               words_per_signature=per_signature, keccak_per_signature=keccak_per_signature,
               sparse_budget_per_signature=budget_per_signature, minimum_stack_log=minimum_log,
               initial_folding_factor=folding_factor, checked_measured_files=checked,
               predicted_domain_reduction_intervals=intervals,
               model_points=[point(n) for n in [1, 5, 44, 45, 64, 1264, 1265, 1310, 1311, 1400]])
args.output.with_suffix('.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(summary, indent=2))
