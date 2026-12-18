#!/usr/bin/env python3
"""Validate matching inputs and summarize complete old/new addition proofs."""
import csv
import hashlib
import json
from pathlib import Path
from statistics import median
import sys

SOURCE = Path(sys.argv[1]).resolve()
OUT = Path(sys.argv[2]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
report = json.loads((SOURCE / 'report.json').read_text())
assert report['allocator'] == 'system'
assert report['workers'] == report['rayon_threads'] == 4
assert report['log_inv_rate'] == 1
assert report['rounds'] == 3
assert len(report['runs']) == 16 and all(r['accepted'] for r in report['runs'])
assert len(report['negative_controls']) == 2
assert {c['count'] for c in report['negative_controls']} == {4096, 65536}
backends = ['v14_boolean_rs64', 'word_add_with_permutation']
for count in [4096, 65536]:
    for round_ in range(4):
        pair = [r for r in report['runs'] if r['count'] == count and r['round'] == round_]
        assert len(pair) == 2 and {r['backend'] for r in pair} == set(backends)
        for field in ['logical_input_checksum_noncryptographic', 'witness_generation_ms', 'salt', 'primary_words']:
            assert pair[0][field] == pair[1][field], (count, round_, field)
        assert pair[0]['primary_words'] == 3 * count + 1
    salts = {r['logical_input_checksum_noncryptographic'] for r in report['runs'] if r['count'] == count}
    assert len(salts) == 4
for control in report['negative_controls']:
    assert len(control['controls']) == 2
    assert {c['control'] for c in control['controls']} == {'wrong_sum', 'wrong_entry_nonce'}
    assert all(c['old_rejected'] and c['word_rejected'] for c in control['controls'])


def stats(values):
    values = list(values)
    return {'median': median(values), 'min': min(values), 'max': max(values)}


cases = []
rows = []
for count in [4096, 65536]:
    case = {'count': count, 'primary_words': 3 * count + 1}
    for backend in backends:
        runs = [r for r in report['runs'] if r['count'] == count and r['backend'] == backend and not r['warmup']]
        assert len(runs) == 3
        case[backend] = {field: stats(r[field] for r in runs)
                         for field in ['outer_prove_ms', 'verify_ms', 'proof_bytes']}
        if backend == 'v14_boolean_rs64':
            case[backend].update({field: stats(r[field] for r in runs)
                                  for field in ['packing_ms', 'prove_after_packing_ms']})
        for r in runs:
            rows.append({field: r.get(field) for field in
                         ['backend', 'count', 'round', 'salt', 'primary_words',
                          'logical_input_checksum_noncryptographic', 'witness_generation_ms',
                          'outer_prove_ms', 'packing_ms', 'prove_after_packing_ms', 'verify_ms', 'proof_bytes']})
    case['prover_speedup'] = case[backends[0]]['outer_prove_ms']['median'] / case[backends[1]]['outer_prove_ms']['median']
    case['verifier_speedup'] = case[backends[0]]['verify_ms']['median'] / case[backends[1]]['verify_ms']['median']
    case['witness_generation_ms'] = stats(r['witness_generation_ms'] for r in report['runs']
                                         if r['count'] == count and r['backend'] == backends[0] and not r['warmup'])
    case['key_preparation'] = next(k for k in report['key_preparation'] if k['count'] == count)
    cases.append(case)

summary = {'scope': report['scope'], 'allocator': 'system', 'workers': 4, 'rayon_threads': 4,
           'measured_repeats': 3, 'warmups_per_backend_and_count': 1,
           'security_and_commitment': report['security_and_commitment'],
           'entry_tuple': report['entry_tuple'], 'complete_valid_proofs_accepted': 16,
           'measured_valid_proofs': 12, 'malformed_proofs_rejected': 8,
           'inputs_match_in_all_pairs': True, 'distinct_salted_witnesses': True,
           'cases': cases}
(OUT / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
with (OUT / 'measured-runs.csv').open('w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator='\n')
    writer.writeheader()
    writer.writerows(rows)
evidence = [{'name': p.name, 'bytes': p.stat().st_size,
             'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
            for p in sorted(SOURCE.iterdir()) if p.is_file()]
(OUT / 'evidence.json').write_text(json.dumps({'retained_directory': str(SOURCE), 'files': evidence}, indent=2) + '\n')
print(json.dumps({'cases': len(cases), 'accepted': 16, 'malformed_rejected': 8, 'out': str(OUT)}))
