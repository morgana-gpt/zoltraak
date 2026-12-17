"""Read-only final-integration artifact audit. No key/proof/build invocation."""
from pathlib import Path
from collections import defaultdict
import csv, hashlib, json, math, statistics, subprocess
from audit_common import load, file_record, statement_and_frames

BASE=Path('/home/codex/work/evm-message-proof-artifacts')
PANEL=BASE/'final-integrated-prover';OUT=BASE/'final-integrated-prover-independent-audit'
REPO=Path('/home/codex/work/lean-agents/copy-opcodes');NODE=BASE/'boolean-matrix-levels-runtime'
def dump(name,x):(OUT/name).write_text(json.dumps(x,indent=2)+'\n')
def write(name,rows):
    with(OUT/name).open('w',newline='')as f:
        w=csv.DictWriter(f,list(rows[0]),lineterminator='\n');w.writeheader();w.writerows(rows)
manifest=load(PANEL/'root-manifest.json');source=manifest['source_commit'];assert source=='1bb30176777c0132a928adb5bb238407be60c51b'
snapshots={v['build_time_worktree_path']:v for v in manifest['historical_source_snapshot']['source_snapshots']}
frozen=[];historical=[]
for arm in ['baseline_build','final_build']:
    for expected in manifest[arm]['files']:
        path=expected['path']
        if path in snapshots:
            v=snapshots[path];actual=file_record(v['frozen_copy']);assert actual['sha256']==expected['sha256']==v['sha256']
            relative=str(Path(path).relative_to('/home/codex/work/lean'))
            blob=subprocess.check_output(['git','show',f"{manifest['historical_source_snapshot']['source_commit']}:{relative}"],cwd=REPO)
            assert hashlib.sha256(blob).hexdigest()==v['sha256']
            assert subprocess.check_output(['git','rev-parse',f"{manifest['historical_source_snapshot']['source_commit']}:{relative}"],cwd=REPO,text=True).strip()==v['git_blob']
            historical.append(dict(original_path=path,resolved_copy=actual,pinned_git_blob=v['git_blob'],current_path_matches_old_hash=file_record(path)['sha256']==expected['sha256']))
        else:
            actual=file_record(path);assert actual['sha256']==expected['sha256'] and actual['bytes']==expected['bytes'],path
        frozen.append(actual)
    lib=Path(manifest[arm]['files'][0]['path']);fp=lib.parent.parent/'.fingerprint/rcs-db3df8e7bed6ccad/lib-rcs.json'
    assert load(fp)==manifest[arm]['runtime_fingerprint']
fa=manifest['baseline_build']['runtime_fingerprint'];fb=manifest['final_build']['runtime_fingerprint']
deps=lambda f:{r[1]:r[3]for r in f['deps']}
payloads={n:'c4866c7a3340a58bc097fb5550394b446358d642'for n in ['src/recursive_tensor.rs','src/verifier/matrices.rs','src/verifier/matrices/tests.rs','src/verifier/mod.rs']}
payloads.update({n:'72af8491aadb73ab1395bf9c7b0c84b1041508bc'for n in ['src/verifier/prover/cubic.rs','src/verifier/prover/cubic/ranges.rs','src/verifier/prover/cubic/scheduling_tests.rs']})
source_rows=[]
for path,commit in payloads.items():
    actual=subprocess.check_output(['git','show',f'{source}:{path}'],cwd=REPO);expected=subprocess.check_output(['git','show',f'{commit}:{path}'],cwd=REPO);assert actual==expected,path
    source_rows.append(dict(path=path,reviewed_commit=commit,final_sha256=hashlib.sha256(actual).hexdigest(),bytes=len(actual)))
reports={f'{panel}-{arm}':load(PANEL/f'{panel}-{arm}/report.json')for panel in ['original','gas']for arm in ['baseline','candidate']}
runs=[];ranges=[];proofs=[];files=[];pairs=[];summary=[];setups=[]
for panel in ['original','gas']:
    a=reports[f'{panel}-baseline'];b=reports[f'{panel}-candidate']
    keys=['profile','program_id','protocol_version','log_inv_rate','scope']
    if panel=='original':keys+=['all_components','backend_threads','input_bits','measured_rounds','multipliers','output_bits','rayon_num_threads_env','rusage_scope','source_components','source_width','tuple_words','validation']
    else:keys+=['manifest','timing_scope']
    for key in keys:assert a[key]==b[key],(panel,key)
    assert b['matrix_mode']=='parallel' and b['matrix_plan']==load(NODE/'parallel/report.json')['matrix_plan']
    controls=load(NODE/('selected'if panel=='original'else'gas-selected')/'report.json')
    assert a['program_id']==controls['program_id']
    if panel=='original':
        assert a['validation']==controls['validation'];labels=a['multipliers']
        case_key='copies';schedule=[('warmup',1)]+[(f'round{r+1}',labels[(i+r)%len(labels)])for r in range(3)for i in range(len(labels))]
    else:
        assert a['manifest']==controls['manifest'];labels=[c['label']for c in a['manifest']['cases']];case_key='label'
        schedule=[('warmup',labels[0])]+[(f'round{r+1}',labels[(i+r)%len(labels)])for r in range(3)for i in range(len(labels))]
        trim=lambda v:{k:x for k,x in v.items()if k not in ['packing_ms','validation_ms']}
        assert[trim(v)for v in a['validation']]==[trim(v)for v in controls['validation']]==[trim(v)for v in b['validation']]
    phase_names=sorted({k for report in [a,b]for r in report['runs']for k in r['phase_profile']})
    metrics=['prove_ms','verify_ms','max_rss_kib']+phase_names+['rusage_user_ms','rusage_system_ms']
    for arm,report in [('baseline',a),('candidate',b)]:
        directory=PANEL/f'{panel}-{arm}';assert report['runs']==load(directory/'runs.json') and report['validation']==load(directory/'validation.json')
        assert[(r['round'],r[case_key])for r in report['runs']]==schedule
        setups.append(dict(panel=panel,arm=arm,compile_ms=report['compile_ms'],key_prepare_ms=report['key_prepare_ms'],level_plan_ms=report['setup_phase_profile'].get('Boolean matrix level plan construction',[0,None])[1],cold_warmup_ms=report['runs'][0]['prove_ms'],cold_scatter_maps_ms=report['runs'][0]['phase_profile']['Tiled scatter and linear maps'][1],plan_capacity_bytes=(report.get('matrix_plan')or{}).get('capacity_bytes',0)))
        for label in labels:
            name=f'{label}x'if panel=='original'else label
            for kind in ['header','statement']:
                f=directory/f'{name}-{kind}.json';expected=NODE/('selected'if panel=='original'else'gas-selected')/f'{name}-{kind}.json'
                assert f.read_bytes()==expected.read_bytes()
                files.append(dict(panel=panel,arm=arm,label=label,kind=kind,**file_record(f)))
        saved=defaultdict(list)
        for r in report['runs']:
            label=r[case_key];name=f'{label}x'if panel=='original'else label;p=directory/f"{r['round']}-{name}-proof.bin";data=p.read_bytes()
            assert r['accepted'] and r['changed_statement_rejected'] and len(data)==r['proof_bytes']
            h=load(directory/f'{name}-header.json');st=load(directory/f'{name}-statement.json')
            assert h['instance_bits']==(max(st['counts'])-1).bit_length() and h['final_times']==[]
            packed=r['packed_words']if panel=='original'else next(v['packed_words']for v in report['validation']if v['label']==label)
            assert h['word_bits']==(packed-1).bit_length()
            stack=max(h['word_bits'],16);lane=1<<(stack-6)
            assert r['pcs']==dict(header_domain_words=1<<h['word_bits'],header_word_bits=h['word_bits'],initial_folding_factor=6,lane_words=lane,pcs_domain_words=1<<stack,pcs_stack_log=stack,written_lanes=data[-1],written_words=data[-1]*lane)
            assert data[-1]==math.ceil(packed/lane)
            proofs.append(dict(panel=panel,arm=arm,label=label,round=r['round'],**file_record(p),accepted_reported=True,changed_statement_rejected_reported=True));saved[label].append(data)
            row=dict(panel=panel,arm=arm,label=label,round=r['round'],prove_ms=r['prove_ms'],verify_ms=r['verify_ms'],max_rss_kib=r['max_rss_kib'],proof_bytes=r['proof_bytes'])
            row.update({k:r['phase_profile'].get(k,[0,None])[1]for k in phase_names});row.update(rusage_user_ms=r['rusage']['user_ms'],rusage_system_ms=r['rusage']['system_ms']);runs.append(row)
        assert len(list(directory.glob('*-proof.bin')))==len(schedule)
        assert all(all(d==v[0]for d in v)for v in saved.values())
        for label in labels:
            measured=[r for r in runs if r['panel']==panel and r['arm']==arm and r['label']==label and r['round']!='warmup'];assert len(measured)==3
            for metric in metrics:
                values=[r[metric]for r in measured if r[metric]is not None]
                ranges.append(dict(panel=panel,arm=arm,label=label,metric=metric,samples=len(values),min_value=min(values)if values else None,median_value=statistics.median(values)if values else None,max_value=max(values)if values else None,samples_values=json.dumps(values),unit='KiB'if metric=='max_rss_kib'else'ms'))
        files.extend(dict(panel=panel,arm=arm,label='',kind=n,**file_record(directory/n))for n in ['report.json','runs.json','validation.json'])
    pp=[]
    for round_,label in schedule:
        name=f'{label}x'if panel=='original'else label;file=f'{round_}-{name}-proof.bin';x=(PANEL/f'{panel}-baseline'/file).read_bytes();y=(PANEL/f'{panel}-candidate'/file).read_bytes();assert x==y
        pp.append(dict(file=file,sha256=hashlib.sha256(x).hexdigest()));pairs.append(dict(panel=panel,**pp[-1]))
    parity=load(PANEL/f'{panel}-root-parity.json');assert parity[f'all_{2*len(schedule)}_accepted_and_changed_coordinate_rejected'] and parity['paired_identical_proofs']==pp
    table={(r['arm'],r['label'],r['metric']):r['median_value']for r in ranges if r['panel']==panel}
    for label in labels:
        row=dict(panel=panel,label=label)
        for arm in ['baseline','candidate']:
            for n,k in [('prove','prove_ms'),('verify','verify_ms'),('matrix','Contraction inactive matrices'),('common','Tiled common quadratic layer'),('source_fold','Contraction source folds')]:row[f'{arm}_{n}_median_ms']=table[arm,label,k]
        row.update(prove_delta_ms=row['candidate_prove_median_ms']-row['baseline_prove_median_ms'],prove_delta_percent=100*(row['candidate_prove_median_ms']/row['baseline_prove_median_ms']-1));summary.append(row)

cli=load(PANEL/'cli/report.json');assert cli==load(PANEL/'cli-prove.stdout.json');verify=load(PANEL/'cli-verify.stdout.json')
claim=load(BASE/'independent-success-claim.json');witness=load('/home/codex/work/lean/ZoltraakEVM/.lake/optimization-pass/nested-success-combined-witness.json')
assert load(PANEL/'cli/claim.json')==claim==witness['claim']
statement,frames,initial,final=statement_and_frames(claim,witness['frames'])
assert load(PANEL/'cli/statement.json')==statement
assert load(PANEL/'cli/metadata.json')==dict(version=1,source_counts=[len(v)for v in witness['frames']])
assert load(PANEL/'cli/header.json')==load(PANEL/'original-candidate/1x-header.json')
assert(PANEL/'cli/proof.bin').read_bytes()==(PANEL/'original-candidate/round1-1x-proof.bin').read_bytes()
assert cli['accepted'] and verify['accepted'] and cli['proof_bytes']==verify['proof_bytes']==115105
assert cli['message']['initial_boundary']==initial and cli['message']['final_boundary']==final
assert cli['matrix_evaluation']=='parallel' and cli['program_id']==reports['original-candidate']['program_id']
cli_files=[file_record(PANEL/'cli'/n)for n in ['claim.json','header.json','metadata.json','proof.bin','report.json','statement.json']]+[file_record(PANEL/'cli-verify.stdout.json')]
audit=dict(result='PASS',scope='Saved JSON/hash/Git-source audit only. No build, key, oracle, proof generation or cryptographic re-verification.',paired_panel_unique_runs=70,reported_accepted=70,reported_changed_statement_rejected=70,exact_comparisons=35,additional_cli_proof_generation_runs=1,additional_independent_claim_cli_verify_acceptance=True,all_within_case_proof_bytes_identical=True,boundaries_and_headers_exact_match_independently_audited_node_panel=True,cli_public_statement_independently_reconstructed=True,source_commit=source,reviewed_source_payloads=source_rows,historical_source_resolution=historical,fingerprint_equal_fields={k:fa[k]==fb[k]for k in fa},different_dependency_fingerprints=[k for k in deps(fa)if deps(fa)[k]!=deps(fb)[k]],setup=setups,summary=summary,cli={k:cli[k]for k in ['compile_ms','key_prepare_ms','prepare_ms','prove_ms','verify_ms','packed_words','proof_bytes','matrix_evaluation','matrix_plan','build','phase_profile']},cli_separate_verify_ms=verify['verify_ms'],cli_files=cli_files,caveats=['70 paired runs include four warmups; medians/ranges exclude warmups. The separate CLI generation is additional, not one of the70.','Acceptance and negative rejection are retained execution decisions, not independent crypto re-verification by this audit.','Negative checks flip tag89 to88; no separate semantic-root/output mutation is claimed.','Baseline historical source paths have legitimately evolved. Immutable snapshot copies and pinned Git blobs, not live paths, identify its build sources.','Baseline and final runtime fingerprint metadata match in every recorded field, including all dependency fingerprints; different source/library/executable hashes still identify different implementations. Caller activation/reporting differs explicitly.','Cold CLI/eager-map preparation remains distinct from warmed proof medians; compilation/key setup/packing/verification excluded.','Three samples per case; separate ordered processes, no causal stage additivity or confidence bounds.','Workload repetition is not a block, transaction batch or one larger EVM message.'])
dump('audit.json',audit);dump('frozen-files.json',frozen);write('summary.csv',summary);write('ranges.csv',ranges);write('runs.csv',runs);write('proof-files.csv',proofs);write('artifact-files.csv',files);write('setup.csv',setups);write('source-payloads.csv',source_rows)
print(json.dumps({'result':'PASS','runs':70,'pairs':35,'cli_sha256':file_record(PANEL/'cli/proof.bin')['sha256'],'summary':summary},indent=2))
