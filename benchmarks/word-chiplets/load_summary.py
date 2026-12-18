#!/usr/bin/env python3
"""Validate and summarize the complete proof and tiling benchmark records."""
import csv
import hashlib
import json
from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

SOURCE = Path(sys.argv[1]).resolve()
OUT = Path(sys.argv[2]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
report = json.loads((SOURCE / 'report.json').read_text())
assert report['workers'] == report['rayon_threads'] == 4
assert report['allocator'] == 'system'
assert report['case_count'] == 22 and report['rounds'] == 3
assert report['micro_repeats'] == 15
assert report['invalid_result_proofs_rejected'] == 3
assert len(report['proofs']) == 88 and all(p['accepted'] for p in report['proofs'])
fixtures = {f['name']: f for f in report['fixtures']}
hashes = defaultdict(set)
round_hashes = defaultdict(set)
for proof in report['proofs']:
    f = fixtures[proof['case']]
    checksum = proof['logical_input_checksum_noncryptographic']
    hashes[(f['base_visits_per_family'], f['composition'], proof['round'])].add(checksum)
    round_hashes[(f['name'])].add(checksum)
    assert proof['round_salt'] == proof['round']
    assert proof['warmup'] == (proof['round'] == 0)
    assert proof['outer_prove_ms'] + 0.001 >= proof['profile']['total_ms']
    assert proof['profile']['primary_words'] == f['primary_words'] == 9 * f['base_visits_per_family']
    assert sum(x['live'] for x in f['occupancy']) == f['relation_invocations'] == 3 * f['base_visits_per_family']
assert all(len(values) == 1 for values in hashes.values())
assert all(len(values) == 4 for values in round_hashes.values())


def stats(values):
    values = list(values)
    return {'median': median(values), 'min': min(values), 'max': max(values)}


def write_csv(name, rows):
    rows = list(rows)
    with (OUT / name).open('w', newline='') as out:
        writer = csv.DictWriter(out, fieldnames=list(rows[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


stages = ['layout_compile_ms', 'pack_ms', 'matrix_and_secondary_tiling_ms',
          'commitment_and_ood_ms', 'batching_and_transpose_ms',
          'sumcheck_and_pcs_opening_ms', 'total_ms']
cases = []
for name, f in fixtures.items():
    proofs = [p for p in report['proofs'] if p['case'] == name and not p['warmup']]
    assert len(proofs) == 3
    c = {k: v for k, v in f.items() if k not in ['source_counts', 'generation_and_key_ms', 'key_ms']}
    c['proof'] = {key: stats(p[key] for p in proofs) for key in
                  ['outer_prove_ms', 'verify_ms', 'return_cleanup_ms', 'proof_bytes']}
    c['profile'] = {key: stats(p['profile'][key] for p in proofs) for key in stages}
    c['image_bytes'] = {
        'live': 8 * sum(s['ports'] * s['live'] for s in f['occupancy']),
        'padded': 8 * sum(s['ports'] * s['padded'] for s in f['occupancy']),
    }
    c['families'] = []
    for family in proofs[0]['profile']['families']:
        chiplet = family['chiplet']
        c['families'].append({'chiplet': chiplet, 'live': family['live_invocations'],
                              'prove_ms': stats(next(x['prove_ms'] for x in p['profile']['families']
                                                    if x['chiplet'] == chiplet) for p in proofs)})
    micro = next(t['runs'] for t in report['tiling'] if t['case'] == name)
    c['micro'] = {}
    for stage in dict.fromkeys(t['stage'] for t in micro):
        samples = [t for t in micro if t['stage'] == stage]
        assert len(samples) == 15
        c['micro'][stage] = {key: stats(t[key] for t in samples) for key in ['wall_ms', 'release_ms']}
    c['fused_fraction_of_outer'] = stats(p['profile']['matrix_and_secondary_tiling_ms'] / p['outer_prove_ms'] for p in proofs)
    cases.append(c)

summary = {'schema': 1, 'scope': report['scope'], 'workers': 4, 'rayon_threads': 4,
           'allocator': 'system', 'warmups_per_fixture': 1, 'measured_rounds': 3,
           'micro_repeats': 15, 'accepted_full_proofs': 88,
           'measured_accepted_full_proofs': 66, 'malformed_result_proofs_rejected': 3,
           'matched_partition_checksums': True, 'distinct_round_checksums': True,
           'timings': 'Only the supplied source directory is included; execution manifests record excluded preflight runs, if any.',
           'cases': cases}
(OUT / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')

proof_rows = []
for p in report['proofs']:
    row = {key: p[key] for key in ['case', 'round', 'warmup', 'round_salt', 'logical_input_checksum_noncryptographic',
                                  'accepted', 'outer_prove_ms', 'verify_ms', 'return_cleanup_ms', 'proof_bytes']}
    row.update({key: p['profile'][key] for key in stages})
    for family in [0, 1, 6]:
        row[f'chiplet_{family}_ms'] = next(x['prove_ms'] for x in p['profile']['families'] if x['chiplet'] == family)
    proof_rows.append(row)
write_csv('proof-runs.csv', proof_rows)
write_csv('tiling-samples.csv', ({'case': t['case'], **sample} for t in report['tiling'] for sample in t['runs']))
write_csv('occupancy.csv', ({'case': f['name'], **s} for f in report['fixtures'] for s in f['occupancy']))

evidence = []
for path in sorted(SOURCE.iterdir()):
    if path.is_file():
        evidence.append({'name': path.name, 'bytes': path.stat().st_size,
                         'sha256': hashlib.sha256(path.read_bytes()).hexdigest()})
(OUT / 'evidence.json').write_text(json.dumps({'retained_directory': str(SOURCE), 'files': evidence}, indent=2) + '\n')
print(json.dumps({'cases': len(cases), 'accepted': 88, 'measured': 66, 'output': str(OUT)}))
