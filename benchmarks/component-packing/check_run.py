#!/usr/bin/env python3
"""Full proof/rejection gate for component-row packing from exact frozen artifacts."""
import argparse,json,os,resource,subprocess
from pathlib import Path
import compare_run as h

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ['baseline','candidate','output']:p.add_argument(key,type=Path)
    p.add_argument('--cases',default='n1,n2,n8,n63,n64,n65,cold1,cold3,cold8,mixed,ragged-rows,variable-n65,hot')
    p.add_argument('--workers',type=int,choices=[1,4],default=4)
    p.add_argument('--anchors',type=Path,help='Prior same-context gate; require complete proof streams to match')
    p.add_argument('--native-input',action='store_true')
    p.add_argument('--component-profile',choices=['component','component_words'],default='component')
    a=p.parse_args();root=h.root_directory();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    h.require(a.component_profile!='component_words'or a.native_input,'native word profile requires prepared native inputs')
    native_words=a.component_profile=='component_words';changed_roles=();prior_reports=None
    if a.anchors:
        prior_reports=json.loads((a.anchors.resolve()/'report.json').read_text())
        changed_roles=h.changed_anchor_roles(a.component_profile,prior_reports[a.cases.split(',')[0]])
    watched=['compare.rs','compare_run.py','check.rs','check_run.py','synthetic.rs','native_oracle.rs']
    for path in watched:
        snapshot=out/'source-snapshot'/path;snapshot.parent.mkdir(parents=True,exist_ok=True);snapshot.write_bytes((root/'benchmarks/component-packing'/path).read_bytes())
    provenance=dict(arguments={k:str(v)if isinstance(v,Path)else v for k,v in vars(a).items()},sources={s:h.sha(root/'benchmarks/component-packing'/s)for s in watched},runtimes={},complete=False)
    bins={}
    for label,path in [('baseline',a.baseline.resolve()),('candidate',a.candidate.resolve())]:
        bins[label],provenance['runtimes'][label]=h.compile_driver(root,path,label,out,'check.rs',native_words=native_words)
    h.save(out/'provenance.json',provenance)
    specs={'baseline_old':('baseline','baseline'),'candidate_old':('candidate','baseline'),'component':('candidate',a.component_profile)}
    children={};logs={};ready={};reports={};completed=False;cases=a.cases.split(',')
    def cap():resource.setrlimit(resource.RLIMIT_AS,(12<<30,12<<30))
    try:
        for role,(runtime,backend)in specs.items():
            logs[role]=(out/f'{role}.stderr').open('w')
            children[role]=subprocess.Popen([str(bins[runtime]),str(out/role),cases[0],backend,str(a.workers)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=logs[role],text=True,bufsize=1,env=dict(os.environ,RAYON_NUM_THREADS=str(a.workers)),preexec_fn=cap)
            ready[role]=h.read_reply(children[role],900)
        for ordinal,name in enumerate(cases):
            if ordinal:ready={role:h.request(child,dict(op='select',case=name))for role,child in children.items()}
            for field in ['source_sha256','statement_sha256','statement']:
                h.require(all(v[field]==ready['baseline_old'][field]for v in ready.values()),'source/public mismatch')
            rows=[];positive={}
            for salt in [0,1]:
                group={}
                if a.native_input:
                    for role,child in children.items():h.prepare_input(child,f'{name}-positive{salt}',salt,point_oracle=salt==0)
                for role,child in children.items():
                    value=h.prove_prepared(child,f'{name}-positive{salt}')if a.native_input else h.sample(child,f'{name}-positive{salt}',salt)
                    value['role']=role;rows.append(value);group[role]=value
                    if salt==1:positive[role]=value
                h.comparable(group)
            for fault in range(6):
                group={}
                if a.native_input:
                    for role,child in children.items():h.prepare_input(child,f'{name}-false{fault}',1,fault=fault)
                for role,child in children.items():
                    value=h.prove_prepared(child,f'{name}-false{fault}',fault=fault)if a.native_input else h.sample(child,f'{name}-false{fault}',1,fault=fault)
                    value['role']=role;rows.append(value);group[role]=value
                h.comparable(group)
            controls={}
            for role,child in children.items():
                old=positive[role]
                controls[role]=h.request(child,dict(op='controls',proof_file=old['proof_file'],header=old['header']))
                h.require(all(v is True for k,v in controls[role].items()if k!='event'),'malformed control failed')
            cross=[]
            for reader,writer,expected in [('baseline_old','candidate_old',True),('candidate_old','baseline_old',True),('candidate_old','component',False),('component','candidate_old',False)]:
                old=positive[writer]
                value=h.request(children[reader],dict(op='verify_external',proof_file=old['proof_file'],header=old['header']))
                h.require(value['accepted']==expected,'cross-profile control failed');value.update(reader=reader,writer=writer,expected=expected);cross.append(value)
            reports[name]=dict(ready=ready,samples=rows,controls=controls,cross_profile=cross,native_input=a.native_input,changed_protocol_roles=list(changed_roles))
            h.save(out/'report.json',reports)
            print(json.dumps(dict(case=name,complete=True,valid=6,false_rejected=18,malformed_rejected=21,cross=4)),flush=True)
        for child in children.values():h.request(child,dict(op='exit'))
        completed=True
    finally:
        usage=h.cleanup(children,logs,completed);h.save(out/'child-usage.json',usage)
    h.require(all(v['returncode']==0 for v in usage.values()),'gate child failed')
    counts=dict(cases=len(reports),accepted=sum(v['accepted']for r in reports.values()for v in r['samples']),false_rejected=sum(not v['accepted']for r in reports.values()for v in r['samples']),trailing_rejected=sum(v['trailing_rejected']for r in reports.values()for v in r['samples']if v['accepted']),malformed_rejected=sum(sum(v is True for k,v in c.items()if k!='event')for r in reports.values()for c in r['controls'].values()),legacy_exact_stream_pairs=8*len(reports),packed_word_equal_triples=8*len(reports),cross_profile_rejections=2*len(reports),cross_runtime_acceptances=2*len(reports))
    h.save(out/'counts.json',counts)
    counts['packed_word_equal_triples']=sum(len({v['packed_words_sha256']for v in r['samples']if v['id']==identifier})==1 for r in reports.values()for identifier in {v['id']for v in r['samples']})
    counts['logical_witness_equal_triples']=8*len(reports)
    counts['off_cube_native_source_points']=sum(v.get('native_oracle',{}).get('off_cube_points_checked',0)for r in reports.values()for v in r['samples'])
    h.save(out/'counts.json',counts)
    if a.anchors:
        anchor=a.anchors.resolve();previous=prior_reports;matches=[];logical=[]
        for name,report in reports.items():
            old=previous[name]
            h.require(h.changed_anchor_roles(a.component_profile,old)==changed_roles,'inconsistent gate anchor profile tags')
            for role,ready in report['ready'].items():
                for key in ['source_sha256','statement_sha256']+([]if role in changed_roles else ['program_id']):
                    h.require(ready[key]==old['ready'][role][key],f'anchor context changed: {name}/{role}/{key}')
            for row in report['samples']:
                prior=next(r for r in old['samples']if r['role']==row['role']and r['id']==row['id'])
                if row['role']in changed_roles:
                    h.require(row['frames_sha256']==prior['frames_sha256']and row['accepted']==prior['accepted'],'native changed-layout semantics differ')
                    h.require(row['logical_frames_sha256']==row['frames_sha256'],'native decoder differs')
                    logical.append(dict(case=name,id=row['id'],accepted=row['accepted'],logical_frames_sha256=row['logical_frames_sha256'],proof_sha256=row['proof_sha256']))
                    continue
                for key in ['frames_sha256','packed_words_sha256','packed_word_count','header','accepted','proof_sha256']:
                    h.require(row[key]==prior[key],f'anchor sample changed: {name}/{row["id"]}/{key}')
                h.require(Path(row['proof_file']).read_bytes()==Path(prior['proof_file']).read_bytes(),'anchor proof bytes changed')
                matches.append(dict(case=name,role=row['role'],id=row['id'],accepted=row['accepted'],proof_sha256=row['proof_sha256']))
        h.save(out/'anchor-checks.json',dict(anchor=str(anchor),anchor_provenance_sha256=h.sha(anchor/'provenance.json'),complete_stream_matches=len(matches),matches=matches,changed_layout_logical_matches=len(logical),logical_matches=logical))
    h.require(all(h.sha(root/'benchmarks/component-packing'/s)==v for s,v in provenance['sources'].items()),'source changed during gate')
    provenance.update(complete=True,child_usage=usage,proof_sha256={str(f.relative_to(out)):h.sha(f)for f in out.glob('*/*.proof')});h.save(out/'provenance.json',provenance)

if __name__=='__main__':main()
