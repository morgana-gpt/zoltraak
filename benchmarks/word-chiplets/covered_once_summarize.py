#!/usr/bin/env python3
"""Summarize matched full medians and same-repetition API/ring IOP cuts."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import statistics


def sha(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file,'sha256').hexdigest()


def timings(rows,key):
    values=[row[key] for row in rows]
    assert len(values)==4
    return dict(median_ms=statistics.median(values),minimum_ms=min(values),maximum_ms=max(values))


def table(path,rows):
    with path.open('w',newline='') as file:
        writer=csv.DictWriter(file,fieldnames=list(rows[0]),lineterminator='\n')
        writer.writeheader();writer.writerows(rows)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();args.output.mkdir(parents=True,exist_ok=True)
    timeline=json.loads((args.run/'timeline.json').read_text())
    manifest=json.loads((args.run/'manifest.json').read_text())
    equality=json.loads((args.run/'metadata-equality.json').read_text())
    assert manifest['mode']=='pilot' and equality['exact'] and len(timeline)==24
    assert manifest['source_metadata_exact_equal'] and manifest['raw_source_frame_hash_equal_each_pair']
    setups={e:json.loads((args.run/e/'setup.json').read_text())for e in ['stock','repeated']}
    primary=[];diagnostics=[];ratios=[];latest_phases=[]
    fields=['layout_compile_ms','pack_ms','commitment_and_ood_ms','permutation_preparation_ms','matrix_and_secondary_tiling_ms',
            'permutation_argument_ms','batching_and_transpose_ms','sumcheck_and_pcs_opening_ms']
    for pattern in ['zero_ordinary','deterministic_dense_ordinary']:
        for engine in ['stock','repeated']:
            rows=[r for r in timeline if r['engine']==engine and r['pattern']==pattern and not r['trace'] and not r['warmup']]
            assert all(not r['accepted'] for r in rows)
            primary.append(dict(pattern=pattern,engine=engine,**timings(rows,'complete_from_source_frames_ms'),
                projection_median_ms=statistics.median(r['projection_ms']for r in rows),
                pack_median_ms=statistics.median(r['packing_ms']for r in rows),
                backend_producer_median_ms=statistics.median(r['backend_producer_ms']for r in rows),
                rejection_median_ms_not_valid_verification_cost=statistics.median(r['rejection_ms']for r in rows),
                proof_bytes=rows[0]['proof_bytes']))
            raw=next(r for r in timeline if r['engine']==engine and r['pattern']==pattern and r['trace'])
            d=raw['diagnostic'];assert d['proof_byte_identical']
            ring_paths=[p for p in d['span_paths']if p['path'][-1]=='Ring switch']
            assert len(ring_paths)==1 and ring_paths[0]['calls']==1
            expected_parent='Tiled PCS opening' if engine=='stock' else 'Word PCS opening'
            assert ring_paths[0]['path']==[expected_parent,'Ring switch']
            ring=ring_paths[0]['inclusive_ms']
            if engine=='stock':
                budget=d['root_budget'];total=budget['whole_traced_proof_ms'];commit=budget['commitment_root_ms'];pcs=budget['pcs_root_ms']
                implementation_residual=budget['unspanned_producer_residual_ms']
                extra=dict(old_budget=budget,old_spans=d['spans'])
            else:
                prof=d['profile'];total=d['proof_ms'];pcs=prof['opening']['pcs_opening_ms']
                roots=[p for p in d['span_paths']if p['path']==['Word base PCS commitment']]
                assert len(roots)==1 and roots[0]['calls']==1
                commit=roots[0]['inclusive_ms']
                disjoint=sum(prof[k]for k in fields)+sum(f['prove_ms']for f in prof['families'])
                implementation_residual=total-disjoint
                closing=prof['sumcheck_and_pcs_opening_ms']-pcs
                explained=sum(prof['opening'][k]for k in ['table_preparation_ms','product_sumcheck_ms','claim_preparation_ms','cleanup_ms'])
                extra=dict(latest_profile=prof,latest_spans=d['spans'],latest_roots=d['all_roots'],latest_disjoint_phase_sum_ms=disjoint,
                    latest_closing_minus_pcs_ms=closing,latest_closing_nonpcs_explained_ms=explained,
                    latest_closing_nonpcs_residual_ms=closing-explained)
                latest_phases.append(dict(pattern=pattern,**{k:statistics.median(r['profile'][k]for r in rows)for k in fields},
                    family_provers_median_ms=statistics.median(sum(f['prove_ms']for f in r['profile']['families'])for r in rows)))
            cut=total-commit-pcs
            assert implementation_residual>=0
            diagnostics.append(dict(engine=engine,pattern=pattern,traced_only_not_primary_median=True,
                complete_from_source_frames_ms=total,commitment_only_ms=commit,pcs_api_ms=pcs,
                iop_api_cut_ms=cut,ring_switch_within_subtracted_pcs_ms=ring,iop_ring_inclusive_cut_ms=cut+ring,
                implementation_residual_ms=implementation_residual,ring_path=ring_paths[0]['path'],geometry=raw.get('geometry',d.get('geometry')),
                **extra))
        old,new=[next(r for r in primary if r['engine']==e and r['pattern']==pattern)for e in ['stock','repeated']]
        ratios.append(dict(pattern=pattern,old_median_ms=old['median_ms'],repeated_median_ms=new['median_ms'],
            ratio_of_full_producer_medians=old['median_ms']/new['median_ms']))
    table(args.output/'producer-totals.csv',primary)
    table(args.output/'ratios.csv',ratios)
    table(args.output/'latest-untraced-phase-medians.csv',latest_phases)
    (args.output/'iop-diagnostics.json').write_text(json.dumps(diagnostics,indent=2)+'\n')
    backend=setups['stock']['backend']
    compact_old={k:v for k,v in setups['stock'].items()if k not in ['backend','patterns']}
    compact_old['backend']={k:v for k,v in backend.items()if k!='components'}
    compact_old['patterns']=[{**{k:v for k,v in p.items()if k!='actual_boolean_abc'},
        'actual_boolean_abc':{k:v for k,v in p['actual_boolean_abc'].items()if k!='components'}}for p in setups['stock']['patterns']]
    summary=dict(scope=__doc__,source_commit=manifest['source_commit'],coverage=dict(source_slots=415,covered=397,inactive_crypto=18,
        all_33_ordinary_no_caller_helpers_included=True,source_metadata_exactly_equal=equality,source_frame_hashes_equal_every_pair=True),
        primary_totals=primary,ratios=ratios,old_setup=compact_old,new_setup=setups['repeated'],
        native_workers_per_child=4,rayon_workers_per_child=4,only_one_producer_active_at_a_time=True,
        address_space_cap_bytes_per_child=24<<30,whole_run_seconds=manifest['wall_seconds'],child_usage=manifest['child_usage'],
        runtime_comparison=manifest['runtime_comparison'],
        native_flag_supplement='native-flag-provenance.json (recovered matching Cargo fingerprint; pinned old manifest itself omits flags)',
        caveats=['Intentionally invalid shared physical source frames; all proofs must reject. No valid EVM execution or gas claim.',
                 'Primary full producer medians are untraced; separate traced API-boundary IOP cuts are not phase medians.',
                 'Old PCS defers ring switching; the ring-inclusive variant adds that exact nested span back once.',
                 'Latest local Phi work is already in the whole producer and is never added twice.',
                 'Latest tracing is materially slower than its untraced primary; do not subtract diagnostics from primary medians.',
                 'No crypto cost: 18 unsupported declarations have identical inactive interfaces on both sides.'],
        artifact_directory=str(args.run.resolve()),
        artifact_sha256={str(p.relative_to(args.run)):sha(p)for p in [args.run/'manifest.json',args.run/'timeline.json',args.run/'metadata-equality.json',
            args.run/'runtime-comparison.json',args.run/'fixture/request.json',args.run/'fixture/coverage.json']+
            sorted((args.run/'stock').iterdir())+sorted((args.run/'repeated').iterdir())if p.is_file()})
    (args.output/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    print(json.dumps(dict(primary=primary,ratios=ratios,iop=[{k:d[k]for k in ['engine','pattern','iop_api_cut_ms','iop_ring_inclusive_cut_ms']}for d in diagnostics]),indent=2))


if __name__=='__main__':
    main()
