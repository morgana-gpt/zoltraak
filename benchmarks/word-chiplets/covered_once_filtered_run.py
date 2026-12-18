#!/usr/bin/env python3
"""Ten-call filtered IOP follow-up against the unchanged initial paired run."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import time
import covered_once_run as common

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]


def main():
    signal.signal(signal.SIGTERM,common.interrupted)
    signal.signal(signal.SIGINT,common.interrupted)
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reference-run',type=Path,required=True)
    parser.add_argument('--old-runtime-manifest',type=Path,required=True)
    parser.add_argument('--new-runtime-manifest',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    reference=args.reference_run.resolve();output=args.output.resolve()
    if output==ROOT or ROOT in output.parents or output==reference or reference in output.parents:
        raise ValueError('Fresh output must be outside checkout and original evidence')
    output.mkdir(parents=True,exist_ok=False)
    source_files=[Path(__file__),HERE/'covered_once_filtered_profile.rs',HERE/'covered_once_run.py',
        HERE.parent/'common-layer-profile/support/profile.rs',HERE/'covered_once_stock_filtered.rs',HERE/'covered_once_repeated_filtered.rs']
    source_hashes={str(p.relative_to(ROOT)):common.digest(p)for p in source_files}
    original=json.loads((reference/'manifest.json').read_text())
    assert original['source_metadata_exact_equal'] and original['traced_proof_bytes_equal'] and original['mode']=='pilot'
    request=reference/'fixture/request.json';assert common.digest(request)==original['request_sha256']
    baseline=json.loads((reference/'timeline.json').read_text())
    expected={(r['engine'],r['pattern']):r for r in baseline if not r['trace']and not r['warmup']and r['salt']==1}
    assert len(expected)==4
    executables={};builds={};env=dict(os.environ,RAYON_NUM_THREADS='4')
    for engine,manifest in [('stock',args.old_runtime_manifest),('repeated',args.new_runtime_manifest)]:
        executables[engine],builds[engine]=common.compile_driver(engine,manifest.resolve(),HERE/f'covered_once_{engine}_filtered.rs',output,env)
    children={};logs=[];timeline=[];usage={};started=time.monotonic()
    try:
        for engine in ['stock','repeated']:
            log=(output/f'{engine}-stderr.log').open('w');logs.append(log)
            child=subprocess.Popen([str(executables[engine]),str(request),str(output/engine)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                stderr=log,text=True,bufsize=1,env=env,preexec_fn=common.cap)
            children[engine]=child
            ready=common.read_reply(child);assert ready['event']=='ready'and ready['engine']==engine
            # Both sides remain byte-identical to the initial compiled source.
            assert json.loads((output/engine/'description.json').read_text())==json.loads((reference/engine/'description.json').read_text())
        def pair(pattern,salt,warmup,trace,order):
            replies=[]
            for engine in order:
                value=dict(op='sample',pattern=pattern,salt=salt,warmup=warmup,trace=trace)
                reply=common.command(children[engine],value)
                assert reply['event']=='sample'and reply['engine']==engine and reply['pattern']==pattern and reply['salt']==salt
                assert reply['trace']==trace and not reply['accepted']
                if salt==1:
                    initial=expected[engine,pattern]
                    assert reply['proof_sha256']==initial['proof_sha256'],'Complete proof differs from initial evidence'
                    assert reply['source_frames_sha256']==initial['source_frames_sha256'],'Original source frames differ'
                if trace:assert reply['diagnostic']['proof_byte_identical']
                timeline.append(reply);replies.append(reply)
                (output/'timeline.json').write_text(json.dumps(timeline,indent=2)+'\n')
                print(json.dumps(dict(engine=engine,pattern=pattern,salt=salt,filtered=trace,matched_initial_proof=salt==1)),flush=True)
            assert replies[0]['source_frames_sha256']==replies[1]['source_frames_sha256']
        pair('zero_ordinary',0,True,False,['stock','repeated'])
        for pattern in ['zero_ordinary','deterministic_dense_ordinary']:
            pair(pattern,1,False,False,['stock','repeated'])
            pair(pattern,1,False,True,['repeated','stock'])
        assert len(timeline)==10
        for engine,child in children.items():
            response=common.command(child,dict(op='exit'));assert response['event']=='exit'
            _,status,ru=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status);assert child.returncode==0
            usage[engine]=dict(returncode=0,peak_rss_kib=ru.ru_maxrss)
    finally:
        for child in children.values():common.cleanup(child)
        for log in logs:log.close()
    assert source_hashes=={str(p.relative_to(ROOT)):common.digest(p)for p in source_files},'Benchmark source changed during execution'
    record=dict(scope=__doc__,source_file_sha256=source_hashes,source_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
        reference_run=str(reference),reference_manifest_sha256=common.digest(reference/'manifest.json'),reference_request_sha256=common.digest(request),
        builds=builds,child_usage=usage,wall_seconds=time.monotonic()-started,source_metadata_identical_to_initial=True,
        salt1_calls=8,all_salt1_proofs_and_frames_match_initial=True,expected_rejection_only=True,
        four_filtered_diagnostics=True,no_new_median_claim=True,native_workers_per_child=4,rayon_workers_per_child=4,address_space_cap_bytes_per_child=24<<30,
        result_sha256={str(p.relative_to(output)):common.digest(p)for p in [output/'timeline.json']+
            sorted((output/'stock').iterdir())+sorted((output/'repeated').iterdir())if p.is_file()})
    (output/'manifest.json').write_text(json.dumps(record,indent=2)+'\n')
    print(json.dumps(dict(passed=True,producer_calls=10,initial_proof_matches=8,children_reaped=True)))


if __name__=='__main__':
    main()
