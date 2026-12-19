#!/usr/bin/env python3
"""Complete RCS row-versus-instance packing comparison from frozen runtimes."""
import argparse,csv,hashlib,json,os,resource,selectors,signal,statistics,subprocess,time
from pathlib import Path
ALIASES={"rcs":"rcs","parallel":"experimental_parallel","primitives":"experimental_primitives","rayon":"rayon","serde_json":"serde_json","tracing":"tracing","leanvm_verifier":"verifier","sha2":"sha2"}
def sha(path):
    with Path(path).open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def save(path, value):
    Path(path).write_text(json.dumps(value, indent=2) + "\n")


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def root_directory():
    for directory in Path(__file__).resolve().parents:
        if (directory / "Cargo.toml").is_file() and (directory / "src/lib.rs").is_file():
            return directory
    raise RuntimeError("cannot find repository root containing Cargo.toml and src/lib.rs")


def interrupted(signum, _frame):
    raise KeyboardInterrupt(f"interrupted by signal {signum}")


def read_reply(process, timeout):
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        if not selector.select(timeout):
            raise TimeoutError(f"child {process.pid} did not reply within {timeout} seconds")
        line = process.stdout.readline()
    if not line:
        raise RuntimeError(f"child {process.pid} ended before reply; inspect stderr log")
    return json.loads(line)


def cleanup(processes, logs, completed):
    """Reap every attached child, including cancellation and protocol failures."""
    previous = {s: signal.signal(s, signal.SIG_IGN) for s in [signal.SIGINT, signal.SIGTERM]}
    usage = {}
    try:
        if not completed:
            for child in processes.values():
                try:
                    os.kill(child.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
        for child in processes.values():
            if child.stdin and not child.stdin.closed:
                try:
                    child.stdin.close()
                except (BrokenPipeError, OSError):
                    pass
        pending = dict(processes)
        deadline = time.monotonic() + 5
        while pending:
            for label, child in list(pending.items()):
                pid, status, info = os.wait4(child.pid, os.WNOHANG)
                if pid:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    usage[label] = {"returncode": child.returncode,
                                    "peak_rss_kib": info.ru_maxrss}
                    child.stdout.close()
                    del pending[label]
            if pending and time.monotonic() >= deadline:
                for child in pending.values():
                    try:
                        os.kill(child.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            if pending:
                time.sleep(0.01)
    finally:
        for log in logs.values():
            log.close()
        for signum, handler in previous.items():
            signal.signal(signum, handler)
    return usage


def compile_driver(root, manifest_path, label, output, source='compare.rs', native_words=False):
    runtime = json.loads(manifest_path.read_text())
    records = runtime["libraries"]
    by_target = {}
    directories = set()
    for record in records:
        path = Path(record["frozen"])
        if not path.is_absolute():
            path = manifest_path.parent / path
        path = path.resolve()
        require(sha(path) == record["sha256"], f"library hash mismatch: {path}")
        directories.add(str(path.parent))
        if record["target"] in ALIASES.values():
            require(record["target"] not in by_target,
                    f"ambiguous direct library target {record['target']}")
            by_target[record["target"]] = path
    require(set(ALIASES.values()) <= by_target.keys(),
            f"missing direct libraries: {set(ALIASES.values()) - by_target.keys()}")
    binary = output / f"{label}-prover"
    command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native",
               str(root / "benchmarks/component-packing" / source)]
    if label == "candidate":
        command += ["--cfg", "component_packing_api"]
        if native_words:command += ['--cfg','native_words_api']
    for alias, target in ALIASES.items():
        command += ["--extern", f"{alias}={by_target[target]}"]
    for directory in sorted(directories):
        command += ["-L", f"dependency={directory}"]
    command += ["-o", str(binary)]
    with (output / f"{label}-build.log").open("w") as log:
        built = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
        try:
            returncode = built.wait()
        except BaseException:
            built.terminate()
            try:
                built.wait(timeout=5)
            except subprocess.TimeoutExpired:
                built.kill()
                built.wait()
            raise
    require(returncode == 0, f"{label} driver compilation failed; inspect build log")
    return binary, {"runtime_manifest": str(manifest_path),
                    "runtime_manifest_sha256": sha(manifest_path),
                    "compiled_source_commit": runtime.get("compiled_source_commit", runtime.get("source_commit")),
                    "libraries": records, "compile_command": command,
                    "executable_sha256": sha(binary), "runtime_metadata": {
                        key: value for key, value in runtime.items() if key != "libraries"}}



def request(process,value,timeout=900):
    process.stdin.write(json.dumps(value)+'\n');process.stdin.flush()
    return read_reply(process,timeout)

def sample(process,identifier,salt,trace=False,fault=None):
    value=request(process,dict(op='sample',id=identifier,salt=salt,trace=trace,fault=fault))
    require(value['event']=='sample'and value['id']==identifier,'sample protocol mismatch')
    require(value['accepted']==(fault is None),'wrong acceptance')
    require(sha(value['proof_file'])==value['proof_sha256'],'proof file mismatch')
    return value

def prepare_input(process,identifier,salt,fault=None,point_oracle=False):
    value=request(process,dict(op='prepare_input',id=identifier,salt=salt,fault=fault,point_oracle=point_oracle))
    require(value['event']=='prepared'and value['id']==identifier,'native preparation protocol mismatch')
    require(value['frames_sha256']==value['logical_frames_sha256'],'independent native decode differs')
    return value

def prove_prepared(process,identifier,trace=False,fault=None):
    value=request(process,dict(op='prove_prepared',id=identifier,trace=trace))
    require(value['event']=='sample'and value['id']==identifier,'native prove protocol mismatch')
    require(value['accepted']==(fault is None),'native proof acceptance differs')
    require(sha(value['proof_file'])==value['proof_sha256'],'native proof file mismatch')
    require(not value['packing_in_primary'],'native materialization charged to primary')
    return value

def comparable(rows):
    require(len({v['frames_sha256']for v in rows.values()})==1,'source frames differ')
    if all(v.get('native_input')for v in rows.values()):
        require(len({v['logical_frames_sha256']for v in rows.values()})==1,'native logical witnesses differ')
        require(all(v['native_oracle']['independent']for v in rows.values()),'missing independent native oracle')
        layouts={v['native_layout']for v in rows.values()}
        if len(layouts)==1:require(len({v['packed_words_sha256']for v in rows.values()})==1,'unchanged native layout differs')
        else:require(rows['component']['native_layout']=='component_word_columns'and rows['baseline_old']['native_layout']==rows['candidate_old']['native_layout']=='legacy_bit_planes','unapproved native layout difference')
    else:
        require(len({v['packed_words_sha256']for v in rows.values()})==1,'committed word tables differ')
        require(len({v['packed_word_count']for v in rows.values()})==1,'committed word counts differ')
    a,b=rows['baseline_old'],rows['candidate_old']
    require(a['packed_words_sha256']==b['packed_words_sha256'],'legacy native input changed')
    require(a['header']==b['header'],'old headers differ')
    require(Path(a['proof_file']).read_bytes()==Path(b['proof_file']).read_bytes(),'legacy proof stream changed')

def diagnostics(value):
    roots={r['path'][0]:r['inclusive_ms']for r in value['span_paths']if len(r['path'])==1}
    commit=roots.get('Tiled commitment',0);pcs=roots.get('Tiled PCS opening',0)
    ring=sum(r['inclusive_ms']for r in value['span_paths']if r['path']==['Tiled PCS opening','Ring switch'])
    return dict(outer_ms=value['prove_ms'],root_spans_ms=roots,root_sum_ms=sum(roots.values()),
        residual_ms=value['prove_ms']-sum(roots.values()),iop_excluding_commitment_pcs_ms=value['prove_ms']-commit-pcs,
        ring_inclusive_iop_ms=value['prove_ms']-commit-pcs+ring,
        boundary='Same traced invocation only; root spans disjoint, nested Ring switch restored once; primary medians separate.')

def stats(v):return dict(min=min(v),median=statistics.median(v),max=max(v))

def balanced_order(salt, ordinal):
    pair=['candidate_old','component']
    if (salt//2+ordinal)%2:pair.reverse()
    return pair+['baseline_old']if(salt+ordinal)%2 else ['baseline_old']+pair

def changed_anchor_roles(component_profile, previous):
    requested={'component':'Rs64Component','component_words':'Rs64ComponentWords'}[component_profile]
    old=previous['ready']['component']['profile']['boolean']
    if old==requested:return ()
    require(old=='Rs64Component'and requested=='Rs64ComponentWords',f'unsupported component anchor transition: {old} -> {requested}')
    return ('component',)

def anchor_group(group, previous, stage, changed_roles=()):
    checks=[]
    for role,value in group.items():
        old=next((r for r in previous['samples']if r['role']==role and r['salt']==value['salt']),None)
        require(old is not None,'missing primary anchor salt/profile')
        if role in changed_roles:
            require(value['frames_sha256']==old['frames_sha256']and value['accepted']==old['accepted'],'changed-layout logical source differs')
            require(value['logical_frames_sha256']==value['frames_sha256'],'changed-layout decoder differs')
            checks.append(dict(stage=stage,role=role,salt=value['salt'],proof_sha256=value['proof_sha256'],semantics_only_new_protocol=True))
            continue
        for key in ['frames_sha256','packed_words_sha256','packed_word_count','header','accepted','proof_sha256']:
            require(value[key]==old[key],f'anchor changed: {value["id"]}/{role}/{key}')
        require(Path(value['proof_file']).read_bytes()==Path(old['proof_file']).read_bytes(),'anchor proof bytes differ')
        checks.append(dict(stage=stage,role=role,salt=value['salt'],proof_sha256=value['proof_sha256']))
    return checks

def main():
    for s in [signal.SIGTERM,signal.SIGINT]:signal.signal(s,interrupted)
    p=argparse.ArgumentParser(description=__doc__)
    for name in ['baseline','candidate','output']:p.add_argument(name,type=Path)
    p.add_argument('--cases',default='n1,n2,n8,n63,n64,n65,hot128,cold1,hot384,cold3,hot1024,cold8,mixed,hot,variable-hot1024,variable-cold8,variable-hot')
    p.add_argument('--samples',type=int,default=8);p.add_argument('--workers',type=int,choices=[1,4],default=4)
    p.add_argument('--trace-samples',type=int,default=4,help='Separate balanced diagnostic salts per case')
    p.add_argument('--producer-samples',type=int,default=0,help='Optional separate producer-only salts, after proof diagnostics')
    p.add_argument('--producer-flat-collector',action='store_true',help='Also measure an illustrative natural-order flat allocation')
    p.add_argument('--anchors',type=Path,help='Complete prior benchmark; compare each primary/trace proof to its same-profile primary stream')
    p.add_argument('--native-input',action='store_true',help='Start primary timing from already materialized owned native W')
    p.add_argument('--component-profile',choices=['component','component_words'],default='component')
    for flag in ['build-only','skip-faults','skip-traces','skip-geometry']:p.add_argument('--'+flag,action='store_true')
    a=p.parse_args();require(a.samples>0,'positive samples required');root=root_directory();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    require(a.component_profile!='component_words'or a.native_input,'native word profile requires native input timing')
    native_words=a.component_profile=='component_words';changed_roles=()
    require(a.trace_samples>=0 and 0<=a.producer_samples<=a.samples,'diagnostic counts must be nonnegative and producer salts must have primary replays')
    trace_count=0 if a.skip_traces else min(a.trace_samples,a.samples)
    watched=['benchmarks/component-packing/compare.rs','benchmarks/component-packing/compare_run.py','benchmarks/component-packing/native_oracle.rs','benchmarks/component-packing/synthetic.rs','benchmarks/common-layer-profile/support/profile.rs']
    for path in watched:
        snapshot=out/'source-snapshot'/path;snapshot.parent.mkdir(parents=True,exist_ok=True);snapshot.write_bytes((root/path).read_bytes())
    manifest=dict(scope=__doc__,source_sha256={s:sha(root/s)for s in watched},runtimes={},cases=[],arguments={k:str(v)if isinstance(v,Path)else v for k,v in vars(a).items()},single_active_prover=True,primary_tracing=False,peak_rss_scope='Whole attached child across all cases and controls')
    manifest['diagnostic_plan']=dict(trace_salts_per_case=trace_count,trace_pair_and_block_order_balanced=trace_count>0 and trace_count%4==0,producer_salts_per_case=a.producer_samples,producer_timing_separate_from_proving=True)
    manifest['primary_metric']='prove_from_native_ms'if a.native_input else 'prove_ms'
    manifest['native_input']=a.native_input;manifest['changed_protocol_roles']=list(changed_roles)
    if a.anchors:
        a.anchors=a.anchors.resolve();old_manifest=json.loads((a.anchors/'manifest.json').read_text())
        require(old_manifest.get('complete'),'anchor benchmark incomplete')
        require(old_manifest['arguments']['workers']==a.workers,'anchor worker count differs')
        require(old_manifest['arguments']['samples']>=a.samples,'anchor salts do not cover primary run')
        require(set(a.cases.split(','))<=set(old_manifest['cases']),'anchor cases do not cover primary run')
        first_previous=json.loads((a.anchors/'cases'/a.cases.split(',')[0]/'report.json').read_text())
        changed_roles=changed_anchor_roles(a.component_profile,first_previous)
        manifest['changed_protocol_roles']=list(changed_roles)
        manifest['anchors']=dict(path=str(a.anchors),manifest_sha256=sha(a.anchors/'manifest.json'),primary_and_trace_stream_checks=0,exact_stream_checks=0,changed_layout_logical_checks=0)
    bins={}
    for label,path in [('baseline',a.baseline.resolve()),('candidate',a.candidate.resolve())]:
        bins[label],manifest['runtimes'][label]=compile_driver(root,path,label,out,native_words=native_words);save(out/'manifest.json',manifest)
    if a.build_only:return
    cases=a.cases.split(',');require(len(cases)==len(set(cases)),'duplicate cases')
    if a.anchors:require(set(cases)<=set(old_manifest['cases']),'anchor cases do not cover primary run')
    known=json.loads(subprocess.check_output([str(bins['baseline']),'--list'],text=True));require(set(cases)<=set(known),'unknown case')
    specs={'baseline_old':('baseline','baseline'),'candidate_old':('candidate','baseline'),'component':('candidate',a.component_profile)}
    children={};logs={};ready={};reports={};completed=False;env=dict(os.environ,RAYON_NUM_THREADS=str(a.workers))
    def cap():resource.setrlimit(resource.RLIMIT_AS,(12<<30,12<<30))
    try:
        for role,(runtime,backend)in specs.items():
            logs[role]=(out/f'{role}.stderr').open('w')
            children[role]=subprocess.Popen([str(bins[runtime]),str(out/role),cases[0],backend,str(a.workers)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=logs[role],text=True,bufsize=1,env=env,preexec_fn=cap)
            ready[role]=read_reply(children[role],900);require(ready[role]['event']=='ready','missing ready')
        for ordinal,name in enumerate(cases):
            cell=out/'cases'/name;cell.mkdir(parents=True)
            if ordinal:
                ready={role:request(child,dict(op='select',case=name))for role,child in children.items()}
            for field in ['source_sha256','statement_sha256','statement']:
                require(all(r[field]==ready['baseline_old'][field]for r in ready.values()),'source/public context mismatch')
            require(ready['baseline_old']['program_id']==ready['candidate_old']['program_id'],'old key changed')
            previous=None;anchor_checks=[]
            if a.anchors:
                previous=json.loads((a.anchors/'cases'/name/'report.json').read_text())
                require(changed_anchor_roles(a.component_profile,previous)==changed_roles,'inconsistent component anchor tags across cases')
                for role,value in ready.items():
                    for key in ['source_sha256','statement_sha256']+([]if role in changed_roles else ['program_id']):
                        require(value[key]==previous['ready'][role][key],f'anchor context differs: {name}/{role}/{key}')
            save(cell/'ready.json',ready)
            rows=[];orders=[];prepared_inputs=[]
            for salt in range(a.samples+1):
                order=balanced_order(salt,ordinal)
                preparation_order=list(reversed(order))if a.native_input else []
                orders.append(dict(salt=salt,order=order,preparation_order=preparation_order));group={}
                for role in preparation_order:
                    value=prepare_input(children[role],f'{name}-salt{salt}',salt,point_oracle=salt==0)
                    value['role']=role;prepared_inputs.append(value)
                for pos,role in enumerate(order):
                    v=prove_prepared(children[role],f'{name}-salt{salt}')if a.native_input else sample(children[role],f'{name}-salt{salt}',salt)
                    v.update(role=role,warmup=salt==0,position=pos);rows.append(v);group[role]=v
                    print(json.dumps(dict(case=name,role=role,salt=salt,prove_ms=v['prove_ms'])),flush=True)
                comparable(group)
                if previous:anchor_checks.extend(anchor_group(group,previous,'primary',changed_roles))
            negatives=[]
            if not a.skip_faults:
                for fault in range(6):
                    group={}
                    if a.native_input:
                        for role,child in children.items():
                            value=prepare_input(child,f'{name}-false{fault}',1,fault=fault);value['role']=role;prepared_inputs.append(value)
                    for role,child in children.items():
                        v=prove_prepared(child,f'{name}-false{fault}',fault=fault)if a.native_input else sample(child,f'{name}-false{fault}',1,fault=fault)
                        v['role']=role;negatives.append(v);group[role]=v
                    comparable(group)
            traces=[];trace_orders=[]
            if not a.skip_traces:
                for salt in range(1,trace_count+1):
                    order=balanced_order(salt,ordinal);preparation_order=list(reversed(order))if a.native_input else []
                    trace_orders.append(dict(salt=salt,order=order,preparation_order=preparation_order));group={}
                    for role in preparation_order:
                        value=prepare_input(children[role],f'{name}-trace{salt}',salt);value['role']=role;prepared_inputs.append(value)
                    for pos,role in enumerate(order):
                        v=prove_prepared(children[role],f'{name}-trace{salt}',trace=True)if a.native_input else sample(children[role],f'{name}-trace{salt}',salt,trace=True)
                        v.update(role=role,position=pos)
                        old=next(r for r in rows if r['role']==role and r['salt']==salt)
                        require(v['proof_sha256']==old['proof_sha256']and v['header']==old['header'],'trace replay differs')
                        v['budget']=diagnostics(v);traces.append(v);group[role]=v
                    comparable(group)
                    if previous:anchor_checks.extend(anchor_group(group,previous,'trace',changed_roles))
            producers=[];producer_orders=[]
            for salt in range(1,a.producer_samples+1):
                order=balanced_order(salt,ordinal);producer_orders.append(dict(salt=salt,order=order));group={}
                for pos,role in enumerate(order):
                    value=request(children[role],dict(op='producer',salt=salt,collect_flat=a.producer_flat_collector))
                    require(value['event']=='producer','producer protocol mismatch')
                    require(value['input_shared_by_profiles']and not value['input_pretransposed']and not value['direct_component_row_packed_producer'],'unexpected producer layout')
                    old=next(r for r in rows if r['role']==role and r['salt']==salt)
                    for key in ['frames_sha256','packed_words_sha256','packed_word_count','header']:
                        require(value[key]==old[key],f'producer primary replay differs: {key}')
                    value.update(role=role,position=pos);producers.append(value);group[role]=value
                for key in ['frames_sha256','natural_producer_bytes','natural_frame_words','collector_sha256']+([]if a.native_input else ['packed_words_sha256']):
                    require(len({v[key]for v in group.values()})==1,f'producer inputs differ: {key}')
            geom=None
            if not a.skip_geometry:
                geom=request(children['candidate_old'],dict(op='geometry',salt=1))
                require(geom['event']=='geometry','missing geometry')
                require(geom['frames_sha256']==next(r['frames_sha256']for r in rows if r['salt']==1),'geometry frames differ')
            cross=[]
            for reader,writer,expected in [('baseline_old','candidate_old',True),('candidate_old','baseline_old',True),('candidate_old','component',False),('component','candidate_old',False)]:
                old=next(r for r in rows if r['role']==writer and r['salt']==1)
                v=request(children[reader],dict(op='verify_external',proof_file=old['proof_file'],header=old['header']))
                require(v['accepted']==expected,'wrong cross-profile decision');v.update(reader=reader,writer=writer,expected=expected);cross.append(v)
            summary={}
            for role in specs:
                selected=[r for r in rows if r['role']==role and not r['warmup']]
                keys=['prove_ms','packing_ms','prove_after_packing_ms','verify_ms','proof_bytes']+(['prove_from_native_ms']if a.native_input else [])
                summary[role]={k:stats([r[k]for r in selected])for k in keys}
                ts=[r for r in traces if r['role']==role]
                if ts:
                    summary[role]['diagnostic_budget_ms']={k:stats([r['budget'][k]for r in ts])for k in ['outer_ms','root_sum_ms','residual_ms','iop_excluding_commitment_pcs_ms','ring_inclusive_iop_ms']}
                    roots=set.intersection(*(set(r['budget']['root_spans_ms'])for r in ts))
                    summary[role]['diagnostic_root_ms']={k:stats([r['budget']['root_spans_ms'][k]for r in ts])for k in sorted(roots)}
            ratios=[]
            for salt in range(1,a.samples+1):
                old=next(r for r in rows if r['role']=='candidate_old'and r['salt']==salt)
                new=next(r for r in rows if r['role']=='component'and r['salt']==salt)
                ratios.append(dict(salt=salt,old_ms=old['prove_ms'],component_ms=new['prove_ms'],speedup=old['prove_ms']/new['prove_ms'],component_faster=new['prove_ms']<old['prove_ms']))
            paired=dict(samples=ratios,speedup=stats([r['speedup']for r in ratios]),component_wins=sum(r['component_faster']for r in ratios))
            producer_summary={}
            for role in specs:
                ps=[v for v in producers if v['role']==role]
                if ps:
                    keys=['generation_ms','packing_ms']+(['collector_ms']if a.producer_flat_collector else [])
                    producer_summary[role]={key:stats([v[key]for v in ps])for key in keys}
            report=dict(case=name,ready=ready,samples=rows,orders=orders,native_input=a.native_input,primary_metric=manifest['primary_metric'],prepared_inputs=prepared_inputs,negative_controls=negatives,diagnostics=traces,trace_orders=trace_orders,producer_diagnostics=producers,producer_orders=producer_orders,producer_summary=producer_summary,anchor_checks=anchor_checks,geometry=geom,cross_profile_controls=cross,summary=summary,paired=paired)
            save(cell/'report.json',report);reports[name]=report;manifest['cases'].append(name)
            if a.anchors:
                manifest['anchors']['primary_and_trace_stream_checks']+=len(anchor_checks)
                manifest['anchors']['changed_layout_logical_checks']+=sum(v.get('semantics_only_new_protocol',False)for v in anchor_checks)
                manifest['anchors']['exact_stream_checks']+=sum(not v.get('semantics_only_new_protocol',False)for v in anchor_checks)
            save(out/'manifest.json',manifest);save(out/'summary.json',{k:v['summary']for k,v in reports.items()})
        for child in children.values():request(child,dict(op='exit'))
        completed=True
    finally:
        usage=cleanup(children,logs,completed);save(out/'child-usage.json',usage)
    require(all(r['returncode']==0 for r in usage.values()),'child did not exit cleanly')
    manifest.update(complete=True,child_usage=usage,producer_diagnostic_count=sum(len(r['producer_diagnostics'])for r in reports.values()),proof_sha256={str(f.relative_to(out)):sha(f)for f in out.glob('*/*.proof')})
    require(all(sha(root/p)==h for p,h in manifest['source_sha256'].items()),'harness changed during run')
    save(out/'manifest.json',manifest)

if __name__=='__main__':main()
