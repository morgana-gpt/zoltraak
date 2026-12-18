#!/usr/bin/env python3
"""Extract checked controlled B/G evidence without running a compiler or prover."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics


def digest(path):
    with Path(path).open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def stats(values):
    return dict(samples=values, minimum=min(values), median=statistics.median(values), maximum=max(values))


def descriptive_fit(cells, traced):
    # Three public regressors, scaled to millions for numerical conditioning.
    # This is an exact descriptive least-squares calculation, not inference.
    x = [[1., c['setup']['ordinary_function_bits_B'] / 1e6,
          c['setup']['formal_boolean_gate_rows_G'] / 1e6] for c in cells]
    y = [(c['diagnostic']['accounting']['inclusive_producer_minus_commitment_and_pcs_ms']
          if traced else c['primary']['complete_prove_ms']['median']) / 1000 for c in cells]
    a = [[sum(v[i] * v[j] for v in x) for j in range(3)]
         + [sum(v[i] * z for v, z in zip(x, y))] for i in range(3)]
    for i in range(3):
        pivot = max(range(i, 3), key=lambda j: abs(a[j][i]))
        a[i], a[pivot] = a[pivot], a[i]
        scale = a[i][i]
        assert abs(scale) > 1e-12
        a[i] = [v / scale for v in a[i]]
        for j in range(3):
            if j != i:
                scale = a[j][i]
                a[j] = [v - scale * z for v, z in zip(a[j], a[i])]
    coefficients = [a[i][-1] for i in range(3)]
    predicted = [sum(v * c for v, c in zip(row, coefficients)) for row in x]
    residuals = [1000 * (actual - estimate) for actual, estimate in zip(y, predicted)]
    return dict(boundary='one traced postpack producer minus its own commitment and PCS roots' if traced
                else 'unsubscribed complete pack-plus-proof medians',
                intercept_seconds=coefficients[0], B_microseconds_per_bit=coefficients[1],
                G_microseconds_per_indexed_row=coefficients[2],
                observed_seconds=y, fitted_seconds=predicted, residuals_ms=residuals,
                maximum_absolute_residual_ms=max(map(abs, residuals)),
                caveat='descriptive five-point fit only: C256, N1, M=3G, all G row packs retained, redundant q-dividing-R family; no universal law or uncertainty estimate')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('artifacts', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    manifest_path = args.artifacts / 'manifest.json'
    manifest = json.loads(manifest_path.read_text())
    assert manifest['completed'] and manifest['build_returncode'] == 0
    assert manifest['runtime_source_commit'] == '74f7da4fa67f2c29d69c0b5fbdc71f8851c16675'
    assert manifest['driver_source_commit'] == '44b28b2d24f3d0df20791d1f05d9bbe478d48c66'
    assert [c['cell'] for c in manifest['cells']] == list(range(5))
    assert digest(args.artifacts / 'controlled-bg') == manifest['executable_sha256']
    assert digest(manifest['runtime_manifest_path']) == manifest['runtime_manifest_sha256']
    runtime = json.loads(Path(manifest['runtime_manifest_path']).read_text())
    library = next(v for v in runtime['libraries'] if v['target'] == 'rcs')
    cells = []
    args.output.mkdir(parents=True, exist_ok=True)
    for record in manifest['cells']:
        i = record['cell']
        assert record['returncode'] == 0
        process = args.artifacts / f'process-cell-{i}'
        for relative, expected in record['result_sha256'].items():
            assert digest(process / relative) == expected, relative
        folder = process / f'result/cell-{i}'
        setup = json.loads((folder / 'setup.json').read_text())
        report = json.loads((folder / 'report.json').read_text())
        samples = report['samples']
        assert len(samples) == 5 and [s['salt'] for s in samples] == list(range(5))
        assert all(s['accepted'] and s['unsubscribed'] and s['warmup'] == (s['salt'] == 0) for s in samples)
        assert report['wrong_public_statement_rejected'] and report['trailing_byte_rejected']
        assert {c['reason'] for c in report['actual_false_proofs']} == {'wrong_result', 'wrong_entry_nonce'}
        assert all(c['emitted_full_proof'] and c['rejected'] for c in report['actual_false_proofs'])
        diagnostic = report['diagnostic']
        assert diagnostic['salt'] == 1 and diagnostic['proof_byte_identical'] and diagnostic['accepted']
        budget = diagnostic['accounting']
        roots = {k: v[1] for k, v in budget['root_spans_exact_singleton_paths'].items()}
        assert 'OOD' in roots
        whole = diagnostic['proof_after_pack_ms']
        assert abs(sum(roots.values()) + budget['unspanned_producer_residual_ms'] - whole) < 1e-6
        assert abs(whole - roots['Tiled commitment'] - roots['Tiled PCS opening'] - budget['inclusive_producer_minus_commitment_and_pcs_ms']) < 1e-6
        assert budget['unspanned_producer_residual_ms'] >= 0
        retained_header = json.loads((folder / 'header.json').read_text())
        scalar_geometry = None
        for sample in samples:
            geometry = dict(sample['geometry'])
            assert geometry.pop('header') == retained_header
            geometry.update(header_sha256=digest(folder / 'header.json'), header_tile_count=len(retained_header['tiles']),
                            header_word_bits=retained_header['word_bits'], header_instance_bits=retained_header['instance_bits'])
            sample['geometry'] = geometry
            assert scalar_geometry is None or scalar_geometry == geometry
            scalar_geometry = geometry
        measured = [s for s in samples if not s['warmup']]
        cell = dict(cell=i, setup=setup, samples=samples, diagnostic=diagnostic,
                    primary={key: stats([s[key] for s in measured]) for key in ['complete_prove_ms', 'packing_ms', 'proof_after_pack_ms', 'verify_ms']},
                    geometry=scalar_geometry, whole_child_peak_rss_kib=record['peak_rss_kib'],
                    whole_child_wall_seconds=record['whole_process_wall_seconds'],
                    controls={k: report[k] for k in ['actual_false_proofs', 'wrong_public_statement_rejected', 'trailing_byte_rejected']},
                    retained_sha256={name: digest(folder / name) for name in ['valid.proof', 'wrong_result.proof', 'wrong_entry_nonce.proof', 'header.json', 'frames.json', 'statement.json', 'setup.json', 'report.json']})
        cells.append(cell)
        (args.output / f'cell-{i}.json').write_text(json.dumps(cell, indent=2) + '\n')
    differences = {}
    for name, pairs, axis in [('gate_sweep', [(3, 1), (1, 4), (3, 4)], 'formal_boolean_gate_rows_G'),
                              ('bit_sweep', [(0, 1), (1, 2), (0, 2)], 'ordinary_function_bits_B')]:
        differences[name] = []
        for lo, hi in pairs:
            a, b = cells[lo], cells[hi]
            delta = b['setup'][axis] - a['setup'][axis]
            d = dict(from_cell=lo, to_cell=hi, axis=axis, additional_units=delta)
            full_delta = b['primary']['complete_prove_ms']['median'] - a['primary']['complete_prove_ms']['median']
            d.update(full_median_difference_ms=full_delta, full_median_microseconds_per_additional_unit=1000 * full_delta / delta)
            for key in ['selected_five_iop_root_sum_ms', 'inclusive_producer_minus_commitment_and_pcs_ms']:
                change = b['diagnostic']['accounting'][key] - a['diagnostic']['accounting'][key]
                d[key + '_diagnostic_difference'] = change
                d[key + '_diagnostic_microseconds_per_additional_unit'] = 1000 * change / delta
            differences[name].append(d)
    a, b = cells[1]['diagnostic'], cells[2]['diagnostic']
    delta_roots = {name: b['accounting']['root_spans_exact_singleton_paths'][name][1] - value[1]
                   for name, value in a['accounting']['root_spans_exact_singleton_paths'].items()}
    delta_residual = b['accounting']['unspanned_producer_residual_ms'] - a['accounting']['unspanned_producer_residual_ms']
    delta_whole = b['proof_after_pack_ms'] - a['proof_after_pack_ms']
    assert abs(sum(delta_roots.values()) + delta_residual - delta_whole) < 1e-6
    summary = dict(scope='valid controlled indexed-row Boolean RCS family; no EVM prediction',
                   artifact_directory=str(args.artifacts), compiled_runtime_source=manifest['runtime_source_commit'],
                   driver_source=manifest['driver_source_commit'], manifest_sha256=digest(manifest_path),
                   runtime_manifest_sha256=manifest['runtime_manifest_sha256'], frozen_rcs_sha256=library['sha256'],
                   executable_sha256=manifest['executable_sha256'], source_sha256=manifest['source_sha256'],
                   config=manifest['config'], native_workers=4, rayon_workers=4, allocator='System',
                   primary='one warmup plus four fresh salted unsubscribed pack+prove calls per cell',
                   diagnostic='one separate same-salt exact proof replay, clock covers prove_owned after packing',
                   rss_scope='whole isolated child includes source/key preparation, checks and proofs',
                   controls=dict(untraced_positive_proofs=25, traced_positive_proofs=5,
                                 emitted_rejected_false_proofs=10, wrong_public_and_trailing_rejections=10),
                   descriptive_fits=dict(untraced_full=descriptive_fit(cells, False),
                                         traced_inclusive_iop=descriptive_fit(cells, True)),
                   finite_differences=differences,
                   middle_to_large_B_diagnostic=dict(whole_after_pack_difference_ms=delta_whole,
                       root_differences_ms=delta_roots, unspanned_residual_difference_ms=delta_residual),
                   cells=[dict(cell=c['cell'], B=c['setup']['ordinary_function_bits_B'], G=c['setup']['formal_boolean_gate_rows_G'],
                               M=c['setup']['unit_boolean_affine_occurrences_M'], primary=c['primary'], geometry=c['geometry'],
                               peak_rss_kib=c['whole_child_peak_rss_kib'], setup=c['setup']) for c in cells])
    (args.output / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    (args.output / 'run-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps({'output': str(args.output), 'cells': len(cells), 'checked': True}))


if __name__ == '__main__':
    main()
