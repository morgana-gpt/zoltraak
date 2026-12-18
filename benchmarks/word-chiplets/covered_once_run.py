#!/usr/bin/env python3
"""Matched persistent old/repeated producers; one active proof at a time."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import selectors
import signal
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MANIFEST_SHA = dict(stock='8b5ae6d81969bd19534be4c57d969a2527bf86ea93f9aace190af27b6df1e85e', repeated='8fbd37c18b6e614a7027faf8a16ab9509007b2456363e74ed6f2d82a9c211d97')
EXPECTED = dict(stock='e32ca14e25309771142a339d761e86fd2f50236a', repeated='376a3ce902e8df2a223516717d11df25ca85b7fc')


def digest(path):
    with Path(path).open('rb') as file:
        return hashlib.file_digest(file,'sha256').hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))


def interrupted(_signum,_frame):
    raise KeyboardInterrupt


def cleanup(child):
    old = [signal.signal(sig,signal.SIG_IGN) for sig in [signal.SIGTERM,signal.SIGINT]]
    try:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        else:
            child.wait()
    finally:
        for sig,handler in zip([signal.SIGTERM,signal.SIGINT],old):
            signal.signal(sig,handler)


def attached_run(command,log,env):
    child = subprocess.Popen(command,stdout=log,stderr=subprocess.STDOUT,env=env,preexec_fn=cap)
    try:
        _,status,usage = os.wait4(child.pid,0)
        child.returncode = os.waitstatus_to_exitcode(status)
        if child.returncode:
            raise RuntimeError(f'Foreground command exited {child.returncode}: {command}')
        return usage
    except BaseException:
        cleanup(child)
        raise


def read_reply(child,timeout=180):
    deadline=time.monotonic()+timeout
    with selectors.DefaultSelector() as selector:
        selector.register(child.stdout,selectors.EVENT_READ)
        while time.monotonic()<deadline:
            if selector.select(min(5,max(0,deadline-time.monotonic()))):
                line=child.stdout.readline()
                if not line:
                    raise RuntimeError(f'Producer {child.pid} ended before its reply')
                return json.loads(line)
    raise TimeoutError(f'Producer {child.pid} reply timed out')


def command(child,value):
    child.stdin.write(json.dumps(value,separators=(',',':'))+'\n')
    child.stdin.flush()
    return read_reply(child)


def compile_driver(engine,manifest_path,source,output,env):
    assert digest(manifest_path)==MANIFEST_SHA[engine],f'Unreviewed {engine} runtime manifest'
    manifest=json.loads(manifest_path.read_text())
    if engine=='repeated':
        assert manifest['rustflags']=='-C target-cpu=native'
    else:
        assert 'target-cpu=native' in manifest['compile_command']
    assert manifest.get('compiled_source_commit',manifest.get('source_commit'))==EXPECTED[engine]
    targets={'rcs','experimental_parallel','experimental_primitives','rayon','serde','serde_json','tracing','sha2','verifier'}
    libraries={}
    for record in manifest['libraries']:
        assert digest(record['frozen'])==record['sha256'],record['target']
        if record['target'] in targets:
            assert record['target'] not in libraries,record['target']
            libraries[record['target']]=Path(record['frozen'])
    assert libraries.keys()==targets
    executable=output/f'{engine}-producer'
    build=['rustc','--edition=2024','-C','opt-level=3','-C','target-cpu=native',str(source),'-L',f"dependency={libraries['rcs'].parent}",'-o',str(executable)]
    for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),
                         ('serde','serde'),('serde_json','serde_json'),('tracing','tracing'),('sha2','sha2'),('leanvm_verifier','verifier')]:
        build+=['--extern',f'{alias}={libraries[target]}']
    with (output/f'{engine}-build.log').open('w') as log:
        attached_run(build,log,env)
    return executable,dict(source=str(source),source_sha256=digest(source),runtime_source=EXPECTED[engine],
        runtime_manifest_path=str(manifest_path),runtime_manifest_sha256=digest(manifest_path),
        libraries_hash_checked=len(manifest['libraries']),build_command=build,executable_sha256=digest(executable),
        native_flag_evidence=(dict(frozen_rcs_rustflags=manifest['rustflags']) if engine=='repeated' else
            dict(retained_driver_compile_command_has_native=True,frozen_rcs_rustflags_recorded=False)))


def main():
    signal.signal(signal.SIGTERM,interrupted)
    signal.signal(signal.SIGINT,interrupted)
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalogue',type=Path,required=True)
    parser.add_argument('--old-runtime-manifest',type=Path,required=True)
    parser.add_argument('--new-runtime-manifest',type=Path,required=True)
    parser.add_argument('--stock-driver',type=Path,default=HERE/'covered_once_stock.rs')
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--mode',choices=['smoke','pilot'],default='smoke')
    args=parser.parse_args()
    output=args.output.resolve()
    if output==ROOT or ROOT in output.parents:
        raise ValueError('Generated data must stay outside Git')
    output.mkdir(parents=True,exist_ok=False)
    env=dict(os.environ,RAYON_NUM_THREADS='4')
    with (output/'prepare.log').open('w') as log:
        attached_run(['python3',str(HERE/'covered_once_prepare.py'),'--catalogue',str(args.catalogue.resolve()),'--output',str(output/'fixture')],log,env)
    request_path=output/'fixture/request.json'
    request=json.loads(request_path.read_text())
    build_info={}
    executables={}
    for engine,manifest,source in [('stock',args.old_runtime_manifest,args.stock_driver),('repeated',args.new_runtime_manifest,HERE/'covered_once_repeated.rs')]:
        executables[engine],build_info[engine]=compile_driver(engine,manifest.resolve(),source.resolve(),output,env)
    runtime_manifests={engine:json.loads(path.read_text()) for engine,path in [('stock',args.old_runtime_manifest),('repeated',args.new_runtime_manifest)]}
    by_target={engine:{row['target']:row['sha256'] for row in manifest['libraries']} for engine,manifest in runtime_manifests.items()}
    shared=sorted(set(by_target['stock'])&set(by_target['repeated']))
    changed=[name for name in shared if by_target['stock'][name]!=by_target['repeated'][name]]
    assert len(shared)==84 and len(shared)-len(changed)==80
    assert changed==['rcs','zoltraak_bitz','zoltraak_dsl_macros','zoltraak_witness_runtime']
    runtime_comparison=dict(shared_named_targets=84,byte_identical_shared_named_targets=80,
        different_targets={name:{engine:by_target[engine][name]for engine in ['stock','repeated']}for name in changed},
        old_frozen_rcs_rustflags_not_recorded=True,unused_crypto_excluded_from_covered_workload=True)
    (output/'runtime-comparison.json').write_text(json.dumps(runtime_comparison,indent=2)+'\n')
    children={}
    logs=[]
    timeline=[]
    usage={}
    started=time.monotonic()
    try:
        for engine in ['stock','repeated']:
            log=(output/f'{engine}-stderr.log').open('w')
            logs.append(log)
            child=subprocess.Popen([str(executables[engine]),str(request_path),str(output/engine)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                stderr=log,text=True,bufsize=1,env=env,preexec_fn=cap)
            children[engine]=child
            ready=read_reply(child)
            assert ready['event']=='ready' and ready['engine']==engine and ready['components']==415,ready
        descriptions={engine:json.loads((output/engine/'description.json').read_text()) for engine in children}
        assert descriptions['stock']==descriptions['repeated'],'Compiled source/layout/ports/signature/image metadata differs'
        assert len(descriptions['stock'])==415
        (output/'metadata-equality.json').write_text(json.dumps(dict(exact=True,source_slots=415,covered=397,inactive=18,
            stock_sha256=digest(output/'stock/description.json'),repeated_sha256=digest(output/'repeated/description.json')),indent=2)+'\n')
        def pair(pattern,salt,warmup,trace,order):
            replies=[]
            for engine in order:
                value=dict(op='sample',pattern=pattern,salt=salt,warmup=warmup,trace=trace)
                reply=command(children[engine],value)
                assert reply['event']=='sample' and reply['engine']==engine and reply['pattern']==pattern and reply['salt']==salt
                assert reply['trace']==trace and not reply['accepted'],reply
                if trace:
                    assert reply['diagnostic']['proof_byte_identical'],reply
                timeline.append(reply)
                replies.append(reply)
                (output/'timeline.json').write_text(json.dumps(timeline,indent=2)+'\n')
                print(json.dumps(dict(engine=engine,pattern=pattern,salt=salt,trace=trace,completed=True)),flush=True)
            assert replies[0]['source_frames_sha256']==replies[1]['source_frames_sha256'],'Raw source frames differ across backends'
            if trace:
                for reply in replies:
                    retained=next(r for r in timeline if r['engine']==reply['engine'] and r['pattern']==pattern and r['salt']==1 and not r['trace'])
                    assert reply['proof_sha256']==retained['proof_sha256'],'Traced proof differs from untraced same-salt proof'
        # Reuse the first zero salt1 proof/diagnostic as the bounded pilot's
        # own sample, rather than rebuilding keys or adding a second smoke run.
        if args.mode=='pilot':
            pair('zero_ordinary',0,True,False,['stock','repeated'])
        pair('zero_ordinary',1,False,False,['stock','repeated'])
        pair('zero_ordinary',1,False,True,['stock','repeated'])
        print(json.dumps(dict(paired_zero_smoke_passed=True,continuing_bounded_pilot=args.mode=='pilot')),flush=True)
        if args.mode=='pilot':
            for salt in [2,3,4]:
                pair('zero_ordinary',salt,False,False,['stock','repeated'] if salt%2 else ['repeated','stock'])
            pattern='deterministic_dense_ordinary'
            pair(pattern,0,True,False,['stock','repeated'])
            for salt in [1,2,3,4]:
                pair(pattern,salt,False,False,['stock','repeated'] if salt%2 else ['repeated','stock'])
            pair(pattern,1,False,True,['stock','repeated'])
        for engine,child in children.items():
            reply=command(child,dict(op='exit'))
            assert reply['event']=='exit'
            _,status,ru=os.wait4(child.pid,0)
            child.returncode=os.waitstatus_to_exitcode(status)
            assert child.returncode==0
            usage[engine]=dict(returncode=child.returncode,peak_rss_kib=ru.ru_maxrss,user_seconds=ru.ru_utime,system_seconds=ru.ru_stime)
    finally:
        for child in children.values():
            cleanup(child)
        for log in logs:
            log.close()
    record=dict(scope=__doc__,mode=args.mode,source_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
        request_sha256=digest(request_path),builds=build_info,runtime_comparison=runtime_comparison,child_usage=usage,wall_seconds=time.monotonic()-started,
        only_one_proof_active_at_a_time=True,balanced_measured_order=args.mode=='pilot',native_workers_per_child=4,rayon_workers_per_child=4,
        address_space_cap_bytes_per_child=24<<30,no_backend_rebuild=True,expected_rejection_only=True,
        source_metadata_exact_equal=True,raw_source_frame_hash_equal_each_pair=True,traced_proof_bytes_equal=True,
        result_sha256={str(p.relative_to(output)):digest(p)for p in [output/'timeline.json',output/'metadata-equality.json']+
                       sorted((output/'stock').iterdir())+sorted((output/'repeated').iterdir())if p.is_file()})
    (output/'manifest.json').write_text(json.dumps(record,indent=2)+'\n')
    print(json.dumps(dict(passed=True,mode=args.mode,output=str(output),children_reaped=True)))


if __name__=='__main__':
    main()
