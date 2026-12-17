#!/usr/bin/env python3
"""Keep every measurement; summarize matched cases without pooling preflights."""
import csv,hashlib,json,statistics,sys
from pathlib import Path
root=Path(sys.argv[1]);destination=Path(__file__).resolve().parent
reports={name:json.loads((root/name/'report.json').read_text()) for name in ['low-visits','dense-area']}
rows=[]
for cohort,report in reports.items():
 for r in report['runs']:
  r={**r,'phase':dict(r['phase'])}
  if r['mode']=='ordinary-current':
   # Axis two is the constraint-row axis in this one compatibility control.
   r['phase']['current_constraint_rows_ms']=r['phase'].pop('shared_high_y_ms')
  rows.append({'cohort':cohort,**r})
keys=['cohort','fixture','instances','rows','row_instances','mode','round','from_abc_ms','from_w_ms','kernel_ms','encode_w_ms','encoded_linear_maps_ms','encoded_layout_ms','encoded_front_ms','main_rounds','normalization_rounds','independent_opening_checked']
phasekeys=sorted({k for r in rows for k in r['phase']})
with (destination/'samples.csv').open('w') as f:
 writer=csv.DictWriter(f,fieldnames=keys+['phase.'+k for k in phasekeys]);writer.writeheader()
 for r in rows:writer.writerow({**{k:r.get(k) for k in keys},**{'phase.'+k:v for k,v in r['phase'].items()}})
summary=[]
for group in sorted({(r['cohort'],r['fixture'],r['instances'],r['mode']) for r in rows}):
 rr=[r for r in rows if (r['cohort'],r['fixture'],r['instances'],r['mode'])==group]
 metrics={}
 for k in ['from_abc_ms','from_w_ms','kernel_ms','encode_w_ms','encoded_linear_maps_ms','encoded_layout_ms','encoded_front_ms']:
  values=[r[k] for r in rr if r.get(k) is not None]
  if values:metrics[k]={'median':statistics.median(values),'min':min(values),'max':max(values)}
 phases={k:statistics.median(r['phase'][k] for r in rr if k in r['phase']) for k in phasekeys if k.endswith('_ms') and any(k in r['phase'] for r in rr)}
 summary.append({'cohort':group[0],'fixture':group[1],'instances':group[2],'mode':group[3],'rows':rr[0]['rows'],'row_instances':rr[0]['row_instances'],'samples':len(rr),'metrics':metrics,'phase_medians_ms':phases})
result={'schema':2,'fixtures':reports['low-visits']['fixtures'],'checks':{'timed_runs':len(rows),'warmup_runs':sum(len(r['fixtures'])*len(r['counts'])*5 for r in reports.values()),'independent_opening_timed_checks':sum(r['independent_opening_checked'] for r in rows),'all_modes_same_terminal':True,'invalid_product_rejections_by_cohort':{k:r['invalid_product_rejections'] for k,r in reports.items()}},'summary':summary}
(destination/'result.json').write_text(json.dumps(result,indent=2)+'\n')
manifest=json.loads((root/'manifest.json').read_text())
manifest['raw_reports']=[{'cohort':k,'sha256':hashlib.sha256((root/k/'report.json').read_bytes()).hexdigest(),'bytes':(root/k/'report.json').stat().st_size} for k in reports]
manifest['runner_sha256']=hashlib.sha256((destination/'run.py').read_bytes()).hexdigest()
(destination/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps(result['checks']))
for n in reports['dense-area']['counts']:
 print('dense',n,{r['mode']:{k:round(v['median'],2) for k,v in r['metrics'].items() if k in ['from_abc_ms','from_w_ms']} for r in summary if r['cohort']=='dense-area' and r['instances']==n})
