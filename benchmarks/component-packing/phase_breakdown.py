#!/usr/bin/env python3
"""Extract inclusive paths and additive exclusive phase budgets from frozen v2 traces."""
import argparse,csv,json,statistics
from pathlib import Path
import compare_run as h
COMMON='Tiled common quadratic layer'
ROOTS={'Source frame packing':'source_packing','Tiled scatter and linear maps':'scatter_and_maps','Tiled commitment':'commitment','Tiled universal contraction':'universal_contraction','Initial tiling':'initial_tiling','Tiled PCS opening':'pcs_opening'}

def stats(values):return dict(n=len(values),min=min(values),median=statistics.median(values),max=max(values),mean=statistics.fmean(values))
def common_bucket(path):
    mapping={'RS64 message':'rs64_message','RS64 fold':'rs64_fold','Common Boolean messages':'cubic_boolean_messages','Common Boolean binds':'cubic_boolean_binds','Common RS64 normalization':'rs64_normalization','Common RS64 component normalization':'rs64_normalization','Common axis transitions':'axis_transitions','Common native messages':'native_messages','Common native binds':'native_binds','Common bus messages':'bus_messages','Common bus binds':'bus_binds','Common transcript':'transcript'}
    for part in path:
        if part in mapping:return 'common/'+mapping[part]
    if 'Common row and weight setup'in path:return 'common/row_weight_setup_other'
    if 'Tiled product preparation'in path:return 'common/product_preparation'
    if 'Common finalization'in path:return 'common/finalization_other'
    return 'common/round_and_schedule_other'
def budget(trace):
    result={};root_totals={}
    for value in trace['span_paths']:
        path=value['path'];root=path[0];exclusive=value['exclusive_ms']
        if len(path)==1:root_totals[root]=value['inclusive_ms']
        if root==COMMON:key=common_bucket(path[1:])
        elif root=='Tiled scatter and linear maps':
            stages={'Tiled input column scatter':'input_column_scatter','Tiled affine channel maps':'affine_channel_maps','Component Boolean packed allocation':'component_packed_allocation','Component Boolean affine XOR and local transpose':'component_affine_xor_and_local_transpose','Component Boolean zero pack filter':'component_zero_pack_filter'}
            stages.update({'Word-native input columns':'word_native_input_columns','Word-native field affine maps':'word_native_field_affine_maps','Word-native packed allocation':'word_native_packed_allocation','Word-native Boolean affine maps':'word_native_boolean_affine_maps','Word-native zero pack filter':'word_native_zero_pack_filter'})
            found=next((label for span,label in stages.items()if span in path),None)
            key='maps/'+found if found else 'maps/component_boolean_maps'if 'Component Boolean maps'in path else 'maps/scatter_and_other'
        else:key=ROOTS.get(root,'other_root/'+root)
        result[key]=result.get(key,0)+exclusive
    root_sum=sum(root_totals.values());exclusive_sum=sum(result.values())
    h.require(abs(root_sum-exclusive_sum)<1e-6,'exclusive path budget does not match roots')
    result['outside_root_spans']=trace['prove_ms']-root_sum
    h.require(result['outside_root_spans']>-1e-6,'overlapping root spans')
    h.require(abs(sum(result.values())-trace['prove_ms'])<1e-6,'whole budget does not close')
    common=sum(v for k,v in result.items()if k.startswith('common/'))
    h.require(abs(common-root_totals[COMMON])<1e-6,'common budget does not close')
    ring=sum(v['inclusive_ms']for v in trace['span_paths']if v['path']==['Tiled PCS opening','Ring switch'])
    derived=dict(traced_outer_ms=trace['prove_ms'],common_inclusive_ms=common,root_sum_ms=root_sum,iop_excluding_commitment_pcs_ms=trace['prove_ms']-root_totals['Tiled commitment']-root_totals['Tiled PCS opening'],iop_including_ring_ms=trace['prove_ms']-root_totals['Tiled commitment']-root_totals['Tiled PCS opening']+ring)
    return dict(salt=trace['salt'],proof_sha256=trace['proof_sha256'],additive_ms=result,derived_ms=derived,root_inclusive_ms=root_totals)

def csvwrite(path,rows):
    with path.open('w')as f:
        w=csv.DictWriter(f,fieldnames=list(dict.fromkeys(k for row in rows for k in row)));w.writeheader();w.writerows(rows)

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('run',type=Path);p.add_argument('output',type=Path);a=p.parse_args();run=a.run.resolve();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    manifest=json.loads((run/'manifest.json').read_text());h.require(manifest.get('complete'),'run incomplete')
    data={};flat=[];paths=[];raw=[];means=[]
    for name in manifest['cases']:
        report=json.loads((run/'cases'/name/'report.json').read_text());data[name]={}
        for role in report['ready']:
            traces=[r for r in report['diagnostics']if r['role']==role];h.require(bool(traces),'no diagnostics');budgets=[budget(r)for r in traces]
            phases={}
            for kind in ['additive_ms','derived_ms','root_inclusive_ms']:
                keys=set.union(*(set(r[kind])for r in budgets))
                phases[kind]={key:stats([r[kind].get(key,0)for r in budgets])for key in sorted(keys)}
                flat.extend(dict(case=name,role=role,kind=kind,phase=key,**value)for key,value in phases[kind].items())
            outer_mean=phases['derived_ms']['traced_outer_ms']['mean']
            additive_mean={key:value['mean']for key,value in phases['additive_ms'].items()}
            whole_error=sum(additive_mean.values())-outer_mean
            common_error=sum(v for k,v in additive_mean.items()if k.startswith('common/'))-phases['derived_ms']['common_inclusive_ms']['mean']
            h.require(abs(whole_error)<1e-6 and abs(common_error)<1e-6,'additive mean budget does not close')
            means.append(dict(case=name,role=role,traces=len(traces),traced_outer_mean_ms=outer_mean,closure_error_ms=whole_error,**additive_mean))
            tree=[]
            all_paths=sorted(set(tuple(v['path'])for t in traces for v in t['span_paths']))
            for path in all_paths:
                selected=[next((v for v in t['span_paths']if tuple(v['path'])==path),dict(calls=0,inclusive_ms=0,exclusive_ms=0))for t in traces]
                item=dict(path=list(path),calls=stats([v['calls']for v in selected]),inclusive_ms=stats([v['inclusive_ms']for v in selected]),exclusive_ms=stats([v['exclusive_ms']for v in selected]));tree.append(item)
                paths.append(dict(case=name,role=role,path=' / '.join(path),n=len(traces),calls_min=item['calls']['min'],calls_max=item['calls']['max'],**{'inclusive_'+k:v for k,v in item['inclusive_ms'].items()if k!='n'},**{'exclusive_'+k:v for k,v in item['exclusive_ms'].items()if k!='n'}))
            data[name][role]=dict(primary=report['summary'][role],trace_salts=[t['salt']for t in traces],phase_stats=phases,additive_mean_ms=additive_mean,mean_closure_error_ms=whole_error,common_mean_closure_error_ms=common_error,paths=tree,per_trace=budgets)
            raw.extend(dict(case=name,role=role,**b)for b in budgets)
    meta=dict(run=str(run),manifest_sha256=h.sha(run/'manifest.json'),helper_sha256=h.sha(__file__),traces=len(raw),boundary='Each additive budget uses exclusive span paths from one invocation and sums to its traced outer time. Root and nested inclusive rows overlap. Medians are taken per phase over actual traces; medians must not be summed. Primary measurements are untraced and separate. n=1 has no measured spread.',grouping='RS64 message/fold are the fixed-degree initial reduction. Cubic Boolean messages/binds are subsequent common sumcheck rounds. Normalization closes the Boolean packing reduction; WHIR PCS is separate.')
    meta['mean_boundary']='Means of exclusive additive phase buckets close exactly to mean traced outer time. Phase medians/ranges are separate; do not add medians. An absent subspan stays in its instrumented parent bucket, particularly the coarser frozen-v2 control.'
    meta['primary_metric']=manifest.get('primary_metric','prove_ms');meta['native_input']=manifest.get('native_input',False)
    if manifest.get('native_input'):meta['input_boundary']='Owned native W+header already materialized per leg. Generation, format materialization and oracles excluded; ABC, tables/weights, commitment and proving timed. Physical layouts may differ; canonical logical words match.'
    h.save(out/'phase_breakdown.json',dict(metadata=meta,cases=data));csvwrite(out/'phase_breakdown.csv',flat);csvwrite(out/'path_breakdown.csv',paths);h.save(out/'disjoint_per_trace.json',raw);csvwrite(out/'additive_mean_budget.csv',means);h.save(out/'additive_mean_budget.json',means)
    print(json.dumps(dict(cases=len(data),roles=3,traces=len(raw),phase_rows=len(flat),path_rows=len(paths))))

if __name__=='__main__':main()
