#!/usr/bin/env python3
"""Compare transcript-neutral runtime changes on the same complete proof matrix."""
import csv
import hashlib
import json
from pathlib import Path
from statistics import median
import sys

BASE = Path(sys.argv[1]).resolve()
NEW = Path(sys.argv[2]).resolve()
OUT = Path(sys.argv[3]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
old = json.loads((BASE / 'report.json').read_text())
new = json.loads((NEW / 'report.json').read_text())
for r in [old, new]:
    assert r['case_count'] == 22 and r['rounds'] == 3
    assert r['workers'] == r['rayon_threads'] == 4
    assert r['allocator'] == 'system'
    assert len(r['proofs']) == 88 and all(p['accepted'] for p in r['proofs'])
    assert r['invalid_result_proofs_rejected'] == 3

fixtures = [{f['name']: f for f in r['fixtures']} for r in [old, new]]
proofs = [{(p['case'], p['round']): p for p in r['proofs']} for r in [old, new]]
assert fixtures[0].keys() == fixtures[1].keys()
assert proofs[0].keys() == proofs[1].keys()
for name in fixtures[0]:
    for field in ['source_counts', 'family_totals', 'primary_words', 'relation_invocations',
                  'declared_matrix_nonzeros', 'live_matrix_nonzero_applications',
                  'primary_tiles', 'occupancy', 'logical_input_checksum_noncryptographic']:
        assert fixtures[0][name][field] == fixtures[1][name][field], (name, field)
for key in proofs[0]:
    for field in ['logical_input_checksum_noncryptographic', 'round_salt', 'warmup', 'proof_bytes']:
        assert proofs[0][key][field] == proofs[1][key][field], (key, field)

proof_hashes = []
for name in fixtures[0]:
    baseline = (BASE / (name + '.proof')).read_bytes()
    optimized = (NEW / (name + '.proof')).read_bytes()
    assert baseline == optimized, 'complete round-one proof changed: ' + name
    proof_hashes.append({'case': name, 'round_salt': 1, 'bytes': len(baseline),
                         'sha256': hashlib.sha256(baseline).hexdigest(), 'identical': True})


def stats(values):
    values = list(values)
    return {'median': median(values), 'min': min(values), 'max': max(values)}


def timings(r, name):
    p = [p for p in r['proofs'] if p['case'] == name and not p['warmup']]
    result = {field: stats(x[field] for x in p) for field in
              ['outer_prove_ms', 'verify_ms', 'return_cleanup_ms']}
    for field in ['layout_compile_ms', 'pack_ms', 'matrix_and_secondary_tiling_ms',
                  'commitment_and_ood_ms', 'batching_and_transpose_ms',
                  'sumcheck_and_pcs_opening_ms', 'total_ms']:
        result[field] = stats(x['profile'][field] for x in p)
    return result


cases = []
for name in fixtures[0]:
    baseline, optimized = timings(old, name), timings(new, name)
    cases.append({'case': name, 'baseline': baseline, 'optimized': optimized,
                  'prover_speedup': baseline['outer_prove_ms']['median'] / optimized['outer_prove_ms']['median'],
                  'verifier_speedup': baseline['verify_ms']['median'] / optimized['verify_ms']['median']})
summary = {'scope': 'complete accepted mock WordProgram proofs, fixed logical inputs and full round-one proof-byte equality',
           'baseline_directory': str(BASE), 'optimized_directory': str(NEW),
           'workers': 4, 'rayon_threads': 4, 'allocator': 'system',
           'measured_rounds': 3, 'full_proofs_accepted_per_runtime': 88,
           'invalid_result_proofs_rejected_per_runtime': 3,
           'all_88_salts_checksums_and_proof_sizes_match': True,
           'all_22_retained_round_one_proofs_byte_identical': True,
           'proof_hash_scope': 'Only round one was retained in the baseline; no byte-equality claim for other salts.',
           'proof_hashes': proof_hashes, 'cases': cases}
(OUT / 'comparison.json').write_text(json.dumps(summary, indent=2) + '\n')
rows = []
for c in cases:
    row = {'case': c['case'], 'prover_speedup': c['prover_speedup'], 'verifier_speedup': c['verifier_speedup']}
    for runtime in ['baseline', 'optimized']:
        for field, s in c[runtime].items():
            for stat, value in s.items():
                row[f'{runtime}_{field}_{stat}'] = value
    rows.append(row)
with (OUT / 'comparison.csv').open('w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator='\n')
    writer.writeheader()
    writer.writerows(rows)
print(json.dumps({'cases': len(cases), 'full_round_one_proof_files_identical': len(proof_hashes), 'out': str(OUT)}))
