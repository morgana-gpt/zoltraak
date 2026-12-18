#!/usr/bin/env python3
"""Report actual-catalogue producer totals and separate exact traced budgets."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import statistics


def digest(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def timing(samples, field):
    assert len(samples) == 5 and all(sample['unsubscribed'] and sample['expected_rejection'] and not sample['accepted'] for sample in samples)
    values = [sample[field] for sample in samples if not sample['warmup']]
    assert len(values) == 4
    return dict(median_ms=statistics.median(values), minimum_ms=min(values), maximum_ms=max(values))


def csv_file(path, rows):
    with path.open('w', newline='') as file:
        writer = csv.DictWriter(file, fieldnames=list(rows[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((args.run/'manifest.json').read_text())
    setup = json.loads((args.run/'result/setup.json').read_text())
    reports = json.loads((args.run/'result/reports.json').read_text())
    assert manifest['returncode'] == 0 and manifest['mode'] == 'pilot' and len(reports) == 2
    inventory = setup['inventory']
    assert inventory['component_count'] == 897 and len(inventory['unused_helpers']) == 69
    program_totals, diagnostics = [], []
    for result in reports:
        samples = result['samples']
        geometry = samples[1]['geometry']
        assert all(sample['geometry'] == geometry for sample in samples)
        diagnostic = result['diagnostic']
        assert diagnostic['proof_byte_identical'] and diagnostic['expected_rejection'] and diagnostic['traced_not_in_primary_medians']
        program_totals.append(dict(pattern=result['pattern'], components_once=897,
            source_witness_bits=inventory['total_source_witness_bits'], defined_boolean_rows=inventory['actual_boolean_rows'],
            support_span_rows=inventory['boolean_support_span_rows'], kept_row_packs=result['actual_abc']['kept_boolean_row_packs'],
            violated_boolean_rows=result['actual_abc']['violated_boolean_rows'],
            matrix_entries_before_canonical_combination=setup['combined_matrix_entries_before_canonical_combination'],
            **timing(samples,'complete_producer_ms'),
            producer_after_pack_median_ms=timing(samples,'prove_after_pack_ms')['median_ms'],
            packing_median_ms=timing(samples,'packing_ms')['median_ms'],
            rejection_median_ms_not_valid_verifier_cost=timing(samples,'rejection_ms_not_valid_verification_cost')['median_ms'],
            salt0_warmup_complete_producer_ms=samples[0]['complete_producer_ms'],
            witness_generation_ms=result['witness_generation_ms'], actual_abc_scan_ms=result['abc_inventory_ms_outside_proving'],
            proof_bytes=samples[1]['proof_bytes'], **geometry))
        diagnostics.append(dict(pattern=result['pattern'], **diagnostic))
    csv_file(args.output/'producer-totals.csv',program_totals)
    root_rows = [dict(pattern=d['pattern'], root=' / '.join(root['path']), calls=root['calls'], inclusive_ms=root['inclusive_ms'],
                     diagnostic_only=True) for d in diagnostics for root in d['all_nonoverlapping_roots']]
    csv_file(args.output/'diagnostic-roots.csv',root_rows)
    (args.output/'diagnostics.json').write_text(json.dumps(diagnostics,indent=2)+'\n')
    summary = dict(scope='Actual 897-definition preword catalogue, old single-layer Rs64, deliberately rejecting once-each producer-cost probe',
        driver_source_commit=manifest['driver_source_commit'], runtime_source_commit=manifest['runtime_source_commit'],
        runtime_manifest_sha256=manifest['runtime_manifest_sha256'], input_export_sha256=manifest['input_export_sha256'],
        historical_inventory_sha256=manifest['inventory_sha256'], no_backend_rebuild=True,
        native_workers=4,rayon_workers=4,address_space_cap_bytes=24<<30,
        primary_subscriber='none',warmups_per_pattern=1,measured_samples_per_pattern=4,
        complete_proof_bytes_match_separate_traced_diagnostics=True, all_proofs_expected_to_reject=True,
        program_totals=program_totals,
        setup={key:value for key,value in setup.items() if key!='inventory'},
        dimensions={key:value for key,value in inventory.items() if key not in ['components','unused_helpers','historical_csv_geometry_drift']},
        drift_component_count=len({d['id']for d in inventory['historical_csv_geometry_drift']}),
        drift_fields=inventory['historical_csv_geometry_drift'],
        run_wall_seconds=manifest['wall_seconds'],peak_rss_kib=manifest['peak_rss_kib'],
        artifact_directory=str(args.run.resolve()),
        artifact_hashes={str(path.relative_to(args.run)):dict(bytes=path.stat().st_size,sha256=digest(path))
                        for path in [args.run/'manifest.json']+sorted((args.run/'result').iterdir())},
        limitations=['These frames are not a valid EVM execution; ordinary local rows and global balance deliberately fail.',
                     'Rejection latency is not valid-proof verification performance.',
                     'Unsubscribed whole-producer medians and traced same-salt phase diagnostics are separate repetitions.',
                     'The five IOP roots exclude scatter/OOD/residual overhead; inclusive-minus-commitment/PCS is reported separately.',
                     'No per-component multiplication, universal bits/gates cost model, EVM throughput or gas extrapolation.'])
    (args.output/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    print(json.dumps({'program_totals':program_totals,'diagnostic_budgets':[
        {key:d[key]for key in ['pattern','proof_after_pack_ms','nonoverlapping_root_iop_sum_ms','inclusive_producer_minus_commitment_and_pcs_ms','unspanned_producer_residual_ms']}
        for d in diagnostics]},indent=2))


if __name__=='__main__':
    main()
