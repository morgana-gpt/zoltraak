#!/usr/bin/env python3
"""Extract per-cell medians/ranges without summing independent stage medians."""
import json,statistics,sys
from pathlib import Path
base=Path(sys.argv[1]);manifest=json.loads((base/'manifest.json').read_text())
def stats(xs):return {'median':statistics.median(xs),'min':min(xs),'max':max(xs)}
def numeric_tree(values):
    if all(isinstance(x,(int,float))and not isinstance(x,bool)for x in values):return stats(values)
    if all(isinstance(x,dict)for x in values):
        return {k:numeric_tree([x[k]for x in values])for k in values[0]if all(k in x for x in values)and all(isinstance(x[k],(int,float,dict))and not isinstance(x[k],bool)for x in values)}
    return None
summary={'scope':'four balanced measured salts per cell; phase medians are separate diagnostics and do not add to an outer median','conditions':{},'complete_sampled_proofs':80,'byte_identical_diagnostics':16,'actual_false_proof_rejections':44,'retained_old_direct_staged_mixed_proofs_identical':manifest['retained_old_direct_staged_mixed_proofs_identical']}
for condition in ['few_large','many_small','skewed','million_add']:
    report=json.loads((base/condition/'report.json').read_text());run=next(r for r in manifest['runs']if r['condition']==condition)
    out={'primary_words':report['primary_words'],'whole_four_mode_process_peak_rss_kib':run['peak_rss_kib'],'cells':{}}
    for backend in ['old_rs64','direct_word','staged_word','fused_word']:
        samples=[s for s in report['samples']if s['backend']==backend and not s['warmup']]
        cell={field:stats([s[field]for s in samples])for field in ['outer_ms','verify_ms','proof_bytes']}
        cell['measured_positions']=[s['position']for s in samples]
        if backend=='old_rs64':cell['packing_ms']=stats([s['packing_ms']for s in samples])
        else:
            cell['profile']=numeric_tree([s['profile']for s in samples])
            cell['family_local_ms']={str(f['chiplet']):stats([next(x for x in s['profile']['families']if x['chiplet']==f['chiplet'])['prove_ms']for s in samples])for f in samples[0]['profile']['families']}
        diagnostic=next(d for d in report['diagnostics']if d['backend']==backend)
        cell['salt1_diagnostic']={'outer_ms':diagnostic['outer_ms'],'span_totals':diagnostic['span_totals'],'profile':diagnostic['profile']}
        if diagnostic['header']:cell['salt1_diagnostic']['header_geometry']={'word_bits':diagnostic['header']['word_bits'],'instance_bits':diagnostic['header']['instance_bits'],'tile_count':len(diagnostic['header']['tiles'])}
        out['cells'][backend]=cell
    summary['conditions'][condition]=out
(base/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({c:{b:round(v['outer_ms']['median'],3)for b,v in r['cells'].items()}for c,r in summary['conditions'].items()},indent=2))
