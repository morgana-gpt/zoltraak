"""Saved node-level gas-panel audit only; no key/proof/compiler invocation."""
from pathlib import Path
from collections import defaultdict
import csv, json, math, statistics, hashlib
from audit_common import load, file_record, statement_and_frames

BASE=Path('/home/codex/work/evm-message-proof-artifacts')
PANEL=BASE/'boolean-matrix-levels-runtime'
OUT=BASE/'boolean-matrix-levels-independent-audit'
MODES=['selected','parallel']
def dump(name,x):(OUT/name).write_text(json.dumps(x,indent=2)+'\n')
def write(name,rows):
    with (OUT/name).open('w',newline='') as f:
        w=csv.DictWriter(f,list(rows[0]),lineterminator='\n');w.writeheader();w.writerows(rows)
manifest=load(PANEL/'gas-root-manifest.json')
assert file_record(PANEL/'root-manifest.json')['sha256']==manifest['parent_original_manifest_sha256']
build=load(PANEL/'root-manifest.json')['candidate_manifest']
assert file_record(load(PANEL/'root-manifest.json')['manifest_path'])['sha256']==manifest['candidate_manifest_sha256']
assert file_record(manifest['cases_manifest']['path'])['sha256']==manifest['cases_manifest']['sha256']
cases=load(manifest['cases_manifest']['path']);labels=[c['label'] for c in cases['cases']]
reports={m:load(PANEL/f'gas-{m}/report.json')for m in MODES}
for k in ['manifest','program_id','profile','protocol_version','log_inv_rate','scope','timing_scope']:
    assert reports['selected'][k]==reports['parallel'][k],k
assert reports['selected']['manifest']==cases
assert reports['selected']['program_id']==load(PANEL/'selected/report.json')['program_id']
assert reports['selected']['matrix_plan'] is None
assert reports['parallel']['matrix_plan']==load(PANEL/'parallel/report.json')['matrix_plan']
frozen={r['path']:r for r in csv.DictReader(open(BASE/'storage-matched-gas-independent-audit/case-inputs.csv'))}
case_rows=[]; expected_statements={}; input_records=[]
for c in cases['cases']:
    label=c['label']; copies=c['copies']; claim=load(c['claim']); witness=load(c['witness'])
    assert witness['claim']==claim
    for name in ['claim','witness']:
        actual=file_record(c[name]); old=frozen[c[name]]
        assert actual['sha256']==old['sha256'] and actual['bytes']==int(old['bytes'])
        input_records.append(actual)
    st,frames,initial,final=statement_and_frames(claim,witness['frames'])
    anchor=len(witness['frames']);assert anchor==985 and sum(st['counts'][:anchor])==len([r for rows in witness['frames']for r in rows])
    expected=dict(st);expected['counts']=[1 if i==anchor else v*copies for i,v in enumerate(st['counts'])];expected['read_once']=st['read_once']*copies
    expected_statements[label]=expected
    v=next(v for v in reports['selected']['validation']if v['label']==label)
    assert v['execution_gas']==claim['admission']['gas']-claim['expected']['summary']['unused_gas']
    assert v['summed_execution_gas']==v['execution_gas']*copies
    assert v['total_source_visits']==sum(st['counts'][:anchor])*copies
    assert v['public_rows']==len(st['read_once'])*copies
    assert v['packed_words']>0 and all(v['repetition_validation'].values())
    assert v['validation']['initial_boundary']==initial and v['validation']['final_boundary']==final
    for target,base_field in [('total_boolean_rows','boolean_rows'),('total_boolean_terms','boolean_terms'),('total_keccak_permutations','keccak_permutations'),('total_source_port_words','port_words')]:assert v[target]==v['validation'][base_field]*copies
    case_rows.append(dict(label=label,copies=copies,base_execution_gas=v['execution_gas'],summed_execution_gas=v['summed_execution_gas'],public_rows=v['public_rows'],source_visits=v['total_source_visits'],boolean_rows=v['total_boolean_rows'],boolean_terms=v['total_boolean_terms'],keccak_calls=v['total_keccak_permutations'],packed_words=v['packed_words']))
schedule=[('warmup',labels[0])]+[(f'round{r+1}',labels[(i+r)%len(labels)])for r in range(3)for i in range(len(labels))]
runs=[];proofs=[];files=[];ranges=[];pairs=[]
phases=sorted({k for r in reports.values()for run in r['runs']for k in run['phase_profile']})
metrics=['prove_ms','verify_ms','max_rss_kib']+phases+['rusage_user_ms','rusage_system_ms']
for mode,report in reports.items():
    directory=PANEL/f'gas-{mode}'
    assert report['matrix_mode']==mode and report['runs']==load(directory/'runs.json') and report['validation']==load(directory/'validation.json')
    assert[(r['round'],r['label'])for r in report['runs']]==schedule
    for label in labels:
        statement=load(directory/f'{label}-statement.json');header=load(directory/f'{label}-header.json')
        assert statement==expected_statements[label]
        assert header['final_times']==[] and header['instance_bits']==(max(statement['counts'])-1).bit_length()
        for t in header['tiles']:
            assert statement['counts'][t['component']]>>t['instance_bits']&1
            assert t['local']['offset']%(1<<t['local']['free_bits'])==0
        for kind in ['header','statement']:files.append(dict(mode=mode,label=label,kind=kind,**file_record(directory/f'{label}-{kind}.json')))
    saved=defaultdict(list)
    for r in report['runs']:
        label=r['label'];name=f"{r['round']}-{label}-proof.bin";p=directory/name;data=p.read_bytes();v=next(v for v in report['validation']if v['label']==label);h=load(directory/f'{label}-header.json')
        assert r['accepted'] and r['changed_statement_rejected'] and len(data)==r['proof_bytes']
        assert h['word_bits']==(v['packed_words']-1).bit_length()
        stack=max(h['word_bits'],16);lane=1<<(stack-6)
        assert r['pcs']==dict(header_domain_words=1<<h['word_bits'],header_word_bits=h['word_bits'],initial_folding_factor=6,lane_words=lane,pcs_domain_words=1<<stack,pcs_stack_log=stack,written_lanes=data[-1],written_words=data[-1]*lane)
        assert data[-1]==math.ceil(v['packed_words']/lane)
        saved[label].append(data);proofs.append(dict(mode=mode,label=label,round=r['round'],**file_record(p),accepted_reported=True,changed_statement_rejected_reported=True))
        row=dict(mode=mode,label=label,round=r['round'],prove_ms=r['prove_ms'],verify_ms=r['verify_ms'],max_rss_kib=r['max_rss_kib'],proof_bytes=r['proof_bytes'])
        row.update({k:r['phase_profile'].get(k,[0,None])[1]for k in phases});row.update(rusage_user_ms=r['rusage']['user_ms'],rusage_system_ms=r['rusage']['system_ms']);runs.append(row)
    assert len(list(directory.glob('*-proof.bin')))==16
    assert all(all(d==data[0]for d in data)for data in saved.values())
    for label in labels:
        rows=[r for r in runs if r['mode']==mode and r['label']==label and r['round']!='warmup'];assert len(rows)==3
        for metric in metrics:
            values=[r[metric]for r in rows if r[metric] is not None]
            ranges.append(dict(mode=mode,label=label,metric=metric,samples=len(values),min_value=min(values)if values else None,median_value=statistics.median(values)if values else None,max_value=max(values)if values else None,samples_values=json.dumps(values),unit='KiB'if metric=='max_rss_kib'else'ms'))
    files.extend(dict(mode=mode,label='',kind=name,**file_record(directory/name))for name in ['report.json','runs.json','validation.json'])
assert all({k:v for k,v in a.items()if k not in ['packing_ms','validation_ms']}=={k:v for k,v in b.items()if k not in ['packing_ms','validation_ms']}for a,b in zip(reports['selected']['validation'],reports['parallel']['validation']))
for round_,label in schedule:
    name=f'{round_}-{label}-proof.bin';a=(PANEL/'gas-selected'/name).read_bytes();b=(PANEL/'gas-parallel'/name).read_bytes();assert a==b
    pairs.append(dict(file=name,sha256=hashlib.sha256(a).hexdigest()))
for label in labels:
    for kind in ['header','statement']:assert(PANEL/'gas-selected'/f'{label}-{kind}.json').read_bytes()==(PANEL/'gas-parallel'/f'{label}-{kind}.json').read_bytes()
parity=load(PANEL/'gas-root-parity.json');assert parity['all_32_accepted_and_changed_coordinate_rejected'] and parity['paired_identical_proofs']==pairs
t={(r['mode'],r['label'],r['metric']):r['median_value']for r in ranges}
summary=[]
for label in labels:
    row={'label':label}
    for mode in MODES:
        for name,key in [('prove','prove_ms'),('verify','verify_ms'),('inactive','Contraction inactive matrices'),('common','Tiled common quadratic layer'),('source_fold','Contraction source folds'),('level_wall','Boolean matrix level evaluation')]:row[f'{mode}_{name}_median_ms']=t[mode,label,key]
    row.update(prove_delta_ms=row['parallel_prove_median_ms']-row['selected_prove_median_ms'],prove_delta_percent=100*(row['parallel_prove_median_ms']/row['selected_prove_median_ms']-1));summary.append(row)
audit=dict(result='PASS',scope='Read-only saved JSON/hash audit. No key setup, compiler, oracle, proof generation or cryptographic re-verification.',unique_current_panel_runs=32,accepted_flags=32,changed_statement_rejected_flags=32,exact_comparisons=16,all_within_mode_proofs_identical=True,independent_claim_packet_and_frame_count_reconstruction=True,header_scope='Count-derived widths, tile membership/alignment, PCS metadata and paired exact files, not fresh key-based full header validation.',original_manifest_unchanged=True,candidate_binary_unchanged=True,total_with_original_panel_runs=89,total_primary_comparisons=54,input_records=input_records,cases=case_rows,summary=summary,setup={m:{k:v for k,v in reports[m].items()if k in ['compile_ms','key_prepare_ms','matrix_mode','matrix_plan','setup_phase_profile']}for m in MODES},caveats=['Acceptance/rejection are retained harness decisions, not independent cryptographic re-verification.','Negative check changes public tag89 to88, not a semantic storage root/output mutation.','Three measured rounds per case, one warmup per arm; modes are ordered separate processes.','Matched summed gas is repeated reset PermCS work, not a transaction batch/block or larger message.','Every gas case has a different activation mask from original, but arbitrary sparse/thin/deep-key performance is unresolved.'])
dump('gas-audit.json',audit);write('gas-summary.csv',summary);write('gas-ranges.csv',ranges);write('gas-runs.csv',runs);write('gas-proof-files.csv',proofs);write('gas-files.csv',files);write('gas-cases.csv',case_rows)
print(json.dumps({'result':'PASS','runs':32,'pairs':16,'summary':summary},indent=2))
