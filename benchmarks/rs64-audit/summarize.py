#!/usr/bin/env python3
"""Retain samples, verify matched inputs, and separate complete-proof stages."""
import csv
import hashlib
import json
from pathlib import Path
import statistics
import sys

ROOT = Path(sys.argv[1]).resolve()
DEST = Path(__file__).resolve().parent
manifest = json.loads((ROOT / 'manifest.json').read_text())
assert 'finished_utc' in manifest
assert all(r['returncode'] == 0 for r in manifest['runs'])


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def metric(values):
    return dict(zip(['median', 'min', 'max'], [statistics.median(values), min(values), max(values)]))


samples, summary, reports = [], [], {}
for record in manifest['runs']:
    name = record['name']
    if name.startswith('dense-'):
        raw = ROOT / name / 'report.json'
        report = json.loads(raw.read_text())
        assert report['invalid_product_rejected']
        reports[name] = report
        cohort = 'cyclic-and'
        selected = [r for r in report['runs'] if r['round'].startswith('round')]
    elif name.startswith('mixer-'):
        raw = ROOT / (name + '.log')
        report = json.loads(raw.read_text())
        reports[name] = report
        cohort = 'mixer-bare' if report['bare'] else 'mixer-public'
        selected = [{**r, 'instances': report['instances'], 'round': f'round{i + 1}',
                     'rows': report['and_gates'], 'phase_profile': r['profile']} for i, r in enumerate(report['runs'])]
    else:
        continue
    manifest.setdefault('raw_reports', []).append({'name': name, 'sha256': sha(raw), 'bytes': raw.stat().st_size})
    for run in selected:
        # Only disjoint top-level spans enter this stage accounting.
        stages = {p['path'][0]: p['inclusive_ms'] for p in run['phase_tree'] if len(p['path']) == 1}
        residual = run['prove_ms'] - sum(stages.values())
        assert residual >= -0.01, (name, residual)
        for required in ['Tiled scatter and linear maps', 'Tiled commitment', 'Tiled common quadratic layer',
                         'Tiled universal contraction', 'Initial tiling', 'Tiled PCS opening']:
            assert required in stages
        if report['backend'] == 'rs64':
            for required in ['RS64 message', 'RS64 fold', 'Common RS64 normalization']:
                assert required in run['phase_profile']
        if report['backend'] == 'rmfe16':
            for required in ['RMFE16 embedding', 'RMFE16 product projection', 'RMFE16 field table construction', 'Common RMFE normalization']:
                assert required in run['phase_profile']
        samples.append({'cohort': cohort, 'allocator': report['allocator'], 'backend': report['backend'],
                        'instances': run['instances'], 'rows': run['rows'], 'round': run['round'],
                        **{k: run[k] for k in ['prove_ms', 'verify_ms', 'proof_bytes']},
                        'common_ms': stages['Tiled common quadratic layer'], 'residual_ms': max(0, residual),
                        'stages': stages, 'profile': run['phase_profile']})

for group in sorted({(r['cohort'], r['allocator'], r['backend'], r['instances']) for r in samples}):
    runs = [r for r in samples if (r['cohort'], r['allocator'], r['backend'], r['instances']) == group]
    summary.append(dict(zip(['cohort', 'allocator', 'backend', 'instances'], group)) |
                   {'rows': runs[0]['rows'], 'samples': len(runs),
                    'metrics_ms': {k: metric([r[k] for r in runs]) for k in ['prove_ms', 'verify_ms', 'common_ms', 'residual_ms']},
                    'stage_medians_ms': {k: statistics.median(r['stages'][k] for r in runs) for k in runs[0]['stages']},
                    'profile_medians_ms': {k: statistics.median(r['profile'][k][1] for r in runs) for k in runs[0]['profile']},
                    'proof_bytes': [r['proof_bytes'] for r in runs]})

inputs, proofs = [], []
for n in [18318, 73274]:
    variants = [f'dense-{a}-{b}' for a in ['system', 'jemalloc'] for b in ['rs64', 'rmfe16', 'ordinary']]
    source_hashes = {sha(ROOT / v / 'source.json') for v in variants}
    witness_hashes = {next(x['witness_checksum_noncryptographic'] for x in reports[v]['preparation'] if x['instances'] == n) for v in variants}
    assert len(source_hashes) == len(witness_hashes) == 1
    inputs.append({'cohort': 'cyclic-and', 'instances': n, 'source_sha256': source_hashes.pop(),
                   'witness_checksum_noncryptographic': witness_hashes.pop(), 'matched_variants': variants})
    for backend in ['rs64', 'rmfe16', 'ordinary']:
        for r in range(1, 4):
            files = [ROOT / f'dense-{a}-{backend}' / f'round{r}-{n}.proof' for a in ['system', 'jemalloc']]
            assert files[0].read_bytes() == files[1].read_bytes(), files
            proofs.append({'cohort': 'cyclic-and', 'backend': backend, 'instances': n, 'round': r,
                           'sha256': sha(files[0]), 'identical_across_allocators': True})
for cohort in ['public', 'bare']:
    variants = [f'mixer-{cohort}-{a}-{b}' for a in ['system', 'jemalloc'] for b in ['rs64', 'rmfe16', 'ordinary']]
    for r in range(1, 4):
        hashes = {reports[v]['runs'][r - 1]['witness_checksum_noncryptographic'] for v in variants}
        statements = {sha(ROOT / v / f'run{r}-statement.json') for v in variants}
        assert len(hashes) == len(statements) == 1
        inputs.append({'cohort': f'mixer-{cohort}', 'round': r, 'witness_checksum_noncryptographic': hashes.pop(),
                       'statement_sha256': statements.pop(), 'matched_variants': variants})
        for backend in ['rs64', 'rmfe16', 'ordinary']:
            files = [ROOT / f'mixer-{cohort}-{a}-{backend}' / f'run{r}.proof' for a in ['system', 'jemalloc']]
            assert files[0].read_bytes() == files[1].read_bytes(), files
            proofs.append({'cohort': f'mixer-{cohort}', 'backend': backend, 'round': r,
                           'sha256': sha(files[0]), 'identical_across_allocators': True})

kernels = {}
for allocator in ['system', 'jemalloc']:
    raw = ROOT / f'kernel-{allocator}/report.json'
    report = json.loads(raw.read_text())
    assert report['invalid_product_rejections'] == 4
    assert len({str(r['terminal']) for r in report['runs']}) == 1
    manifest['raw_reports'].append({'name': f'kernel-{allocator}', 'sha256': sha(raw), 'bytes': raw.stat().st_size})
    kernels[allocator] = []
    for mode in report['modes']:
        runs = [r for r in report['runs'] if r['mode'] == mode]
        kernels[allocator].append({'mode': mode, 'samples': len(runs),
                                  'from_abc_ms': metric([r['from_abc_ms'] for r in runs]),
                                  'from_w_ms': metric([r['from_w_ms'] for r in runs]),
                                  'phase_medians': {k: statistics.median(r['phase'][k] for r in runs) for k in runs[0]['phase']},
                                  'main_rounds': runs[0]['main_rounds'], 'normalization_rounds': runs[0]['normalization_rounds']})

stages = sorted({k for r in samples for k in r['stages']})
basekeys = ['cohort', 'allocator', 'backend', 'instances', 'rows', 'round', 'prove_ms', 'verify_ms', 'proof_bytes', 'common_ms', 'residual_ms']
with (DEST / 'samples.csv').open('w') as f:
    writer = csv.DictWriter(f, fieldnames=basekeys + stages, lineterminator='\n')
    writer.writeheader()
    for r in samples:
        writer.writerow({k: r[k] for k in basekeys} | r['stages'])
(DEST / 'result.json').write_text(json.dumps({'summary': summary, 'kernels': kernels}, indent=2) + '\n')
(DEST / 'validation.json').write_text(json.dumps({'matched_inputs': inputs, 'allocator_proof_identity': proofs,
    'timed_complete_verified_proofs': len(samples), 'successful_serial_processes': len(manifest['runs']),
    'top_level_stage_accounting_nonoverlapping': True, 'required_production_spans_observed': True}, indent=2) + '\n')
(DEST / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
for r in summary:
    print(r['cohort'], r['allocator'], r['backend'], r['instances'],
          {k: round(v['median'], 2) for k, v in r['metrics_ms'].items()})
print('kernel', json.dumps(kernels, indent=2))
