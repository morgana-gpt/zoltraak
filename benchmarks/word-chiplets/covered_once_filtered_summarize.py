#!/usr/bin/env python3
"""Single-observation filtered IOP cuts; original medians remain unchanged."""
import argparse
import csv
import hashlib
import json
from pathlib import Path


def digest(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file,'sha256').hexdigest()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();args.output.mkdir(parents=True,exist_ok=True)
    manifest=json.loads((args.run/'manifest.json').read_text())
    assert manifest['all_salt1_proofs_and_frames_match_initial'] and manifest['salt1_calls']==8 and manifest['no_new_median_claim']
    timeline=json.loads((args.run/'timeline.json').read_text());assert len(timeline)==10
    rows=[];diagnostics=[]
    for pattern in ['zero_ordinary','deterministic_dense_ordinary']:
        for engine in ['stock','repeated']:
            untraced=next(r for r in timeline if r['engine']==engine and r['pattern']==pattern and not r['trace']and r['salt']==1)
            traced=next(r for r in timeline if r['engine']==engine and r['pattern']==pattern and r['trace'])
            assert not traced['accepted'] and not untraced['accepted']
            assert traced['proof_sha256']==untraced['proof_sha256']
            d=traced['diagnostic'];paths=d['span_paths'];pcs_name='Tiled PCS opening' if engine=='stock' else 'Word PCS opening'
            commit_name='Tiled commitment' if engine=='stock' else 'Word base PCS commitment'
            expected=[[pcs_name],[pcs_name,'Ring switch'],[commit_name]]
            assert sorted(p['path']for p in paths)==sorted(expected) and all(p['calls']==1 for p in paths)
            def exact(path):
                return next(p['inclusive_ms']for p in paths if p['path']==path)
            if engine=='stock':
                whole=d['root_budget']['whole_traced_producer_ms'];commit=exact([commit_name]);pcs=exact([pcs_name])
            else:
                whole=d['proof_ms'];commit=exact([commit_name]);pcs=d['profile']['opening']['pcs_opening_ms']
            ring=exact([pcs_name,'Ring switch']);cut=whole-commit-pcs
            rows.append(dict(engine=engine,pattern=pattern,untraced_single_ms=untraced['complete_from_source_frames_ms'],
                filtered_single_ms=whole,filtered_minus_untraced_single_ms=whole-untraced['complete_from_source_frames_ms'],
                commitment_only_ms=commit,pcs_api_ms=pcs,iop_api_cut_ms=cut,ring_switch_ms=ring,
                iop_ring_inclusive_cut_ms=cut+ring,exact_initial_proof_and_source_hashes=True))
            diagnostics.append(dict(engine=engine,pattern=pattern,diagnostic=d,
                proof_sha256=traced['proof_sha256'],source_frames_sha256=traced['source_frames_sha256']))
    with (args.output/'single-cuts.csv').open('w',newline='') as file:
        writer=csv.DictWriter(file,fieldnames=list(rows[0]),lineterminator='\n');writer.writeheader();writer.writerows(rows)
    (args.output/'filtered-diagnostics.json').write_text(json.dumps(diagnostics,indent=2)+'\n')
    summary=dict(scope=__doc__,source_commit=manifest['source_commit'],reference_run=manifest['reference_run'],
        reference_manifest_sha256=manifest['reference_manifest_sha256'],reference_request_sha256=manifest['reference_request_sha256'],
        source_file_sha256=manifest['source_file_sha256'],rows=rows,
        producer_calls=10,exact_initial_salt1_proof_hash_matches=8,source_metadata_unchanged=True,
        only_three_captured_span_paths_per_filtered_proof=True,all_proofs_expected_reject=True,no_new_medians=True,
        native_workers_per_child=4,rayon_workers_per_child=4,child_usage=manifest['child_usage'],run_seconds=manifest['wall_seconds'],
        caveats=['One untraced and one filtered observation per cell; timing noise may make their difference negative.',
            'Inclusive IOP cut is same-call whole minus commitment and PCS; uncaptured work is not called an unspanned residual.',
            'Ring-inclusive cut adds only RingSwitch nested inside the subtracted PCS API, with no double-added local Phi.',
            '397 covered bodies,18 inactive crypto interfaces and intentionally invalid frames are unchanged from the original run.',
            'Original primary medians and full-trace evidence are not overwritten.'],
        artifact_sha256={str(p.relative_to(args.run)):digest(p)for p in [args.run/'manifest.json',args.run/'timeline.json']+
            sorted((args.run/'stock').iterdir())+sorted((args.run/'repeated').iterdir())if p.is_file()})
    (args.output/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    print(json.dumps(dict(rows=rows,source_proofs_exact=True,no_new_medians=True),indent=2))


if __name__=='__main__':
    main()
