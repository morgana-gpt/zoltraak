#!/usr/bin/env python3
"""Summarize the balanced kernel comparison without adding independent medians."""
import csv,json,statistics,sys
from pathlib import Path
base=Path(sys.argv[1]);conditions=['few_large','many_small','skewed','million_add'];backends=['old_rs64','reference_fused','candidate_fused']
reports={c:json.loads((base/c/'report.json').read_text())for c in conditions}
def stats(values):return {'median':statistics.median(values),'min':min(values),'max':max(values)}
summary={'scope':__doc__,'conditions':{},'cross_layout_mixed_inputs_identical':True}
for salt in range(4):assert len({s['checksum_noncryptographic']for c in conditions[:3]for s in reports[c]['samples']if s['salt']==salt})==1
for condition,report in reports.items():
 cells={}
 for backend in backends:
  samples=[s for s in report['samples']if s['backend']==backend and not s['warmup']]
  cell={k:stats([s[k]for s in samples])for k in ['outer_ms','verify_ms','proof_bytes']}
  cell['peak_rss_kib']=report['child_usage'][backend]['peak_rss_kib']
  if backend!='old_rs64':
   profiles=[s['profile']for s in samples]
   cell['profile_ms']={k:stats([p[k]for p in profiles])for k in ['pack_ms','matrix_and_secondary_tiling_ms','commitment_and_ood_ms','permutation_preparation_ms','permutation_argument_ms','batching_and_transpose_ms','sumcheck_and_pcs_opening_ms']}
   cell['staged_ms']={k:stats([p['staged'][k]for p in profiles])for k in ['visit_projection_ms','matrix_sumcheck_ms','primary_sumcheck_ms']}
   cell['fused_ms']={k:stats([p['staged']['fused_secondary'][k]for p in profiles])for k in ['coefficient_plan_ms','coefficient_materialization_ms','image_materialization_ms','sumcheck_ms']}
  cells[backend]=cell
 summary['conditions'][condition]=cells
(base/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
with (base/'ranges.csv').open('w')as file:
 writer=csv.writer(file);writer.writerow(['condition','backend','outer_median_ms','outer_min_ms','outer_max_ms','verify_median_ms','verify_min_ms','verify_max_ms','process_peak_rss_kib'])
 for condition,cells in summary['conditions'].items():
  for backend,cell in cells.items():writer.writerow([condition,backend,*[cell[k][v]for k in ['outer_ms','verify_ms']for v in ['median','min','max']],cell['peak_rss_kib']])
print(json.dumps({c:{b:round(v['outer_ms']['median'],3)for b,v in cells.items()}for c,cells in summary['conditions'].items()},indent=2))
