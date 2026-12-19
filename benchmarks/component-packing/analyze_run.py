#!/usr/bin/env python3
"""Audit/export a completed run; never generates witnesses or proofs."""
import argparse,csv,gzip,json
from pathlib import Path
import compare_run as h

def order_audit(orders):
    for value in orders:h.require(sorted(value['order'])==['baseline_old','candidate_old','component'],'invalid role order')
    if orders and len(orders)%4==0:
        h.require(sum(v['order'].index('candidate_old')<v['order'].index('component')for v in orders)==len(orders)//2,'unbalanced paired order')
        h.require(sum(v['order'][0]=='baseline_old'for v in orders)==len(orders)//2,'unbalanced reference block order')

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('run',type=Path);p.add_argument('output',type=Path);a=p.parse_args()
    run=a.run.resolve();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    manifest=json.loads((run/'manifest.json').read_text());h.require(manifest.get('complete'),'benchmark incomplete')
    for runtime in manifest['runtimes'].values():
        path=Path(runtime['runtime_manifest']);h.require(h.sha(path)==runtime['runtime_manifest_sha256'],'manifest changed')
        for library in runtime['libraries']:
            artifact=Path(library['frozen']);artifact=artifact if artifact.is_absolute()else path.parent/artifact
            h.require(h.sha(artifact)==library['sha256'],'artifact changed')
    for source,digest in manifest['source_sha256'].items():
        h.require(h.sha(run/'source-snapshot'/source)==digest,'source snapshot changed')
    reports={};rows=[];producer_rows=[];counts=dict(cases=0,measured=0,warmup=0,accepted=0,false_rejected=0,trailing_rejected=0,trace_replays=0,legacy_stream_pairs=0,packed_word_equal_triples=0,logical_witness_equal_triples=0,cross_profile_rejections=0,cross_runtime_acceptances=0,producer_diagnostics=0,prior_primary_and_trace_checks=0,exact_prior_stream_anchors=0,changed_layout_logical_anchors=0,native_decoded_inputs=0,off_cube_native_source_points=0)
    changed_roles=manifest.get('changed_protocol_roles',[])
    anchor=None
    if manifest.get('anchors'):
        anchor=Path(manifest['anchors']['path']);h.require(h.sha(anchor/'manifest.json')==manifest['anchors']['manifest_sha256'],'anchor manifest changed')
    for name in manifest['cases']:
        report=json.loads((run/'cases'/name/'report.json').read_text());reports[name]=report;counts['cases']+=1
        order_audit([v for v in report['orders']if v['salt']>0]);order_audit(report.get('trace_orders',[]));order_audit(report.get('producer_orders',[]))
        for value in report['samples']+report['negative_controls']+report['diagnostics']:
            h.require(h.sha(value['proof_file'])==value['proof_sha256'],'proof file changed')
            counts['accepted']+=value['accepted'];counts['false_rejected']+=not value['accepted'];counts['trailing_rejected']+=value['accepted']and value['trailing_rejected']
            if value.get('native_input'):
                h.require(value['logical_frames_sha256']==value['frames_sha256']and not value['packing_in_primary'],'native boundary or source differs')
                h.require(value['prove_from_native_ms']==value['prove_ms'],'native metric alias differs')
        for salt in range(manifest['arguments']['samples']+1):
            group={r['role']:r for r in report['samples']if r['salt']==salt};h.comparable(group)
            counts['legacy_stream_pairs']+=1;counts['logical_witness_equal_triples']+=1;counts['packed_word_equal_triples']+=len({v['packed_words_sha256']for v in group.values()})==1
        for fault in range(6):
            group={r['role']:r for r in report['negative_controls']if r['fault']==fault}
            if group:h.comparable(group);counts['legacy_stream_pairs']+=1;counts['logical_witness_equal_triples']+=1;counts['packed_word_equal_triples']+=len({v['packed_words_sha256']for v in group.values()})==1
        for trace in report['diagnostics']:
            old=next(r for r in report['samples']if r['role']==trace['role']and r['salt']==trace['salt'])
            h.require(trace['proof_sha256']==old['proof_sha256']and trace['header']==old['header'],'trace replay changed');counts['trace_replays']+=1
        for salt in sorted({r['salt']for r in report['diagnostics']}):
            group={r['role']:r for r in report['diagnostics']if r['salt']==salt};h.comparable(group)
            counts['legacy_stream_pairs']+=1;counts['logical_witness_equal_triples']+=1;counts['packed_word_equal_triples']+=len({v['packed_words_sha256']for v in group.values()})==1
        if anchor:
            previous=json.loads((anchor/'cases'/name/'report.json').read_text());checks=[]
            for stage,values in [('primary',report['samples']),('trace',report['diagnostics'])]:
                for salt in sorted({v['salt']for v in values}):
                    checks.extend(h.anchor_group({v['role']:v for v in values if v['salt']==salt},previous,stage,changed_roles))
            h.require(checks==report['anchor_checks'],'anchor audit transcript differs');counts['prior_primary_and_trace_checks']+=len(checks)
            counts['changed_layout_logical_anchors']+=sum(v.get('semantics_only_new_protocol',False)for v in checks)
            counts['exact_prior_stream_anchors']+=sum(not v.get('semantics_only_new_protocol',False)for v in checks)
        for prepared in report.get('prepared_inputs',[]):
            sample=next(v for v in report['samples']+report['diagnostics']+report['negative_controls']if v['role']==prepared['role']and v['id']==prepared['id'])
            for key in ['logical_frames_sha256','packed_words_sha256','header']:h.require(prepared[key]==sample[key],'prepared native input changed')
            counts['native_decoded_inputs']+=1;counts['off_cube_native_source_points']+=prepared['native_oracle']['off_cube_points_checked']
        for value in report.get('producer_diagnostics',[]):
            old=next(r for r in report['samples']if r['role']==value['role']and r['salt']==value['salt'])
            for key in ['frames_sha256','packed_words_sha256','packed_word_count','header']:h.require(value[key]==old[key],'producer replay changed')
            h.require(not value['input_pretransposed']and not value['direct_component_row_packed_producer']and value['input_shared_by_profiles'],'producer layout changed')
            h.require(value['natural_producer_bytes']==8*value['natural_frame_words']and value['packed_primary_bytes']==8*value['packed_word_count'],'producer byte counts differ')
            counts['producer_diagnostics']+=1;producer_rows.append(dict(case=name,**value))
        counts['measured']+=sum(not r['warmup']for r in report['samples']);counts['warmup']+=sum(r['warmup']for r in report['samples'])
        counts['cross_profile_rejections']+=sum(not r['expected']for r in report['cross_profile_controls']);counts['cross_runtime_acceptances']+=sum(r['expected']for r in report['cross_profile_controls'])
        for role,summary in report['summary'].items():
            roots=summary.get('diagnostic_root_ms',{});budget=summary.get('diagnostic_budget_ms',{})
            row=dict(case=name,role=role,prove_min_ms=summary['prove_ms']['min'],prove_median_ms=summary['prove_ms']['median'],prove_max_ms=summary['prove_ms']['max'],pack_median_ms=summary['packing_ms']['median'],after_packing_median_ms=summary['prove_after_packing_ms']['median'],proof_bytes_median=summary['proof_bytes']['median'])
            row['primary_metric']=manifest.get('primary_metric','prove_ms');row['native_materialization_excluded']=manifest.get('native_input',False)
            if 'prove_from_native_ms'in summary:row['prove_from_native_median_ms']=summary['prove_from_native_ms']['median']
            for key,value in roots.items():row['trace_'+key+'_median_ms']=value['median']
            for key,value in budget.items():row['trace_'+key+'_median_ms']=value['median']
            rows.append(row)
    for relative,digest in manifest['proof_sha256'].items():h.require(h.sha(run/relative)==digest,'manifest proof hash changed')
    if 'producer_diagnostic_count'in manifest:h.require(counts['producer_diagnostics']==manifest['producer_diagnostic_count'],'producer count differs')
    if anchor:h.require(counts['prior_primary_and_trace_checks']==manifest['anchors']['primary_and_trace_stream_checks'],'anchor count differs')
    h.require(all(v['returncode']==0 for v in manifest['child_usage'].values()),'child exit failure')
    h.save(out/'counts.json',counts)
    h.save(out/'summary.json',{name:dict(summary=report['summary'],paired=report['paired'],geometry=report['geometry'],header_geometry={role:next(r['header']for r in report['samples']if r['role']==role and r['salt']==1)for role in report['ready']})for name,report in reports.items()})
    h.save(out/'paired-speedups.json',{name:r['paired']for name,r in reports.items()})
    if producer_rows:
        h.save(out/'producer-diagnostics.json',dict(boundary='Separate host generation/collector/native-materialization diagnostics. Canonical frames match; physical native layouts may differ. No source or native-layout materialization is charged to prove_from_native_ms.',samples=producer_rows,summary={name:r.get('producer_summary',{})for name,r in reports.items()}))
    fields=list(dict.fromkeys(k for row in rows for k in row))
    with(out/'medians.csv').open('w')as f:
        writer=csv.DictWriter(f,fieldnames=fields);writer.writeheader();writer.writerows(rows)
    for name,value in [('manifest',manifest),('raw-reports',reports)]:
        (out/f'{name}.json.gz').write_bytes(gzip.compress((json.dumps(value,separators=(',',':'))+'\n').encode(),mtime=0))
    h.save(out/'audit.json',dict(run=str(run),manifest_sha256=h.sha(run/'manifest.json'),complete=True,helper_sha256=h.sha(__file__),source_sha256=manifest['source_sha256'],child_usage=manifest['child_usage'],artifacts={p.name:h.sha(p)for p in out.iterdir()if p.is_file()},boundaries='Primary values exclude traced diagnostics; IOP cut uses the same invocation outer time minus commitment and PCS; child RSS spans all cases and controls.'))
    print(json.dumps(counts))

if __name__=='__main__':main()
