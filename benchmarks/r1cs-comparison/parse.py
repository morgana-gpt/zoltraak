import csv
import json
import re
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw"
sys.path.insert(0, str(HERE.parent / "common"))
import timings


MIX=['ours_rmfe16','ours_rs64','flock_ag','flock_rs']
APP=['baseline','cut-rmfe16','cut-rs64','cut-flock','public-rmfe16','public-rs64','public-flock']

def load(path):
    return json.loads(path.read_text())

def read(stem):
    d=load(RAW/(stem+'.json'))
    log=(RAW/(stem+'.err')).read_text()
    r=load(RAW/(stem+'.rss.json'))
    assert r['exit_status']==0 and r['peak_rss_bytes']>0
    assert re.findall(r'^RUN (\d+)$',log,re.M)==list('01234567')
    return d,log,r['peak_rss_bytes']

def verify(r):
    assert r['verified'] is True and r['verify_ms']>0 and r['prove_ms']>0
    assert r['proof_bytes']==r['pcs_bytes']+r['other_bytes'] and min(r['pcs_bytes'],r['other_bytes'])>0

def summarize(rows):
    assert len(rows)==7
    return {k:median(x[k] for x in rows) for k in rows[0]}

def mixer(name,lc,t):
    stem=f'{name}_{lc}_{t}'
    d,log,rss=read(stem)
    n=1<<lc
    assert d['and_gates']==2048 and d['log_inv_rate']==1 and d['threads']==t and d['instances']==n
    tiled=name.startswith('ours')
    b=name.split('_')[1]
    records=([d['warmup']] if tiled else [])+d['runs']
    assert len(records)==8
    for i,r in enumerate(records):
        verify(r)
        assert i==r['run']
    if tiled:
        shape=d['shape']
        assert d['bare'] and shape['stack_log']==lc+6 and shape['witness_words']==34*n+1
        assert shape['whir_rates']==([1,4,7] if lc==12 else [1,4,7,10])
        bits=shape['committed_words']*64/n
        rows=timings.tiled(RAW,b,lc,t)
    else:
        assert d['embedded_toml']==(HERE/'configs'/f'm{lc+12}_fast.toml').read_text()
        assert d['pcs_params']['m']==lc+12 and d['log_batch_size']==6
        assert d['pcs_params']['profile']=='fast'
        bits=d['committed_bits']/n
        rows=timings.flock(RAW,b,lc,t)
    for row,r in zip(rows,records[1:]):
        row.update(verify=r['verify_ms'],proof=r['proof_bytes'],pcs=r['pcs_bytes'],rest=r['other_bytes'],
                   wall=r['prove_ms']+(row['witness'] if tiled else 0),
                   us_per_instance=row['prove']*1000/n)
        if not tiled:
            assert min(row['zerocheck'],row['lincheck'])>0
        assert min(row[k] for k in ('commit','check','opening','prove','verify'))>0
    hashes=[r['input_hash'] for r in records]
    assert len(set(hashes))==8
    return dict(prover=name,n=n,threads=t,bits=bits,peak_rss_B=rss,**summarize(rows)),hashes,rows

def save(name,results,samples):
    degree = int((RAW / 'rs64_product_degree').read_text())
    for row in results:
        if 'rs64' in (row.get('mode') or row.get('prover')):
            row['rs64_product_degree'] = degree
    (RAW/(name+'-samples.json')).write_text(json.dumps(samples,indent=2)+'\n')
    (RAW/(name+'-medians.json')).write_text(json.dumps(results,indent=2)+'\n')
    with (HERE/(name+'.csv')).open('w',newline='') as f:
        out=csv.DictWriter(f,list(dict.fromkeys(k for d in results for k in d)),lineterminator="\n")
        out.writeheader()
        out.writerows(results)

def mixers():
    results,samples=[],{}
    for lc in [12,16]:
        ref=None
        for t in [1,10]:
            for name in MIX:
                out,hashes,rows=mixer(name,lc,t)
                if ref is None: ref=hashes
                assert ref==hashes
                results.append(out)
                samples[f'{name}_{lc}_{t}']=rows
                print(name,lc,t,*[round(out[k],2) for k in ['witness','prove','wall','verify','proof']])
    save('mixer',results,samples)

def phases(m,log):
    if 'pcs' in m:
        def get(label):
            key=r'\[prove_union\] '+re.escape(label)+r'[^\n]*?:\s*([\d.]+) ms'
            return float(re.search(key,log)[1])
        inside=float(re.search(r'\[prove_union\] TOTAL\s+([\d.]+) ms',log)[1])
        return dict(witgen=get('witgen'),commit=get('compact q')+get('commit'),
                    check=get('boolean zerocheck + lincheck')+get('wiring GKR + gather'),
                    opening=get('open ('),zc=get('  zerocheck'),lc=get('  lincheck'),
                    adapter_and_cleanup=m['prove_ms']-inside,union=inside,wiring_bytes=m['wiring_bytes'])
    def span(k):
        return m['profile'].get(k,[0,0])[1]
    prefix=span('Tiled paired Keccak rounds 11 through 1')
    return dict(witgen=m['pack_ms'],commit=span('Tiled commitment'),
                check=span('Tiled scatter and linear maps')+span('Tiled common quadratic layer')
                +span('Tiled universal contraction')+prefix,
                opening=span('Initial tiling')+span('Tiled PCS opening'),
                keccak_prefix=prefix,shared_base=span('Tiled packed Keccak base with R1CS'))

def app(name,n,t):
    stem=f'{name}_{n}_{t}'
    d,log,rss=read(stem)
    assert d['mode']==name and d['signatures']==n and d['threads']==t
    logs=re.split(r'^RUN \d+\n',log,flags=re.M)[1:]
    assert len(d['runs'])==len(logs)==8
    linked=name.startswith('public-')
    flock=name.endswith('flock')
    expected_log=18 if n==16 else 22
    rows,hashes=[],[]
    for i,(r,trace) in enumerate(zip(d['runs'],logs)):
        m,k=r['main'],r['keccak']
        assert i==r['run'] and r['calls']==n*186
        assert r['public_bytes_extra']==(400*n*186 if linked else 0)
        assert linked==(k is not None)
        proofs=[m,k] if linked else [m]
        for p in proofs:
            verify(p)
            if i==0 and linked: assert p['rejected']==['input','output','duplicate']
        if flock:
            cfg=m['pcs']
            dim=expected_log+7+int(linked)
            assert cfg['m']==dim and cfg['log_inv_rate']==1 and cfg['profile']=='fast' and cfg['log_batch_size']==6
            assert (HERE/f'configs/m{dim}_fast.toml').is_file()
        else:
            assert m['stack']==expected_log+int(name=='baseline')
        hashes.append((r['input_hash'],r['endpoint_hash'],r['counts'][:19],r['boolean_rows']))
        if i==0: continue
        info=phases(m,trace)
        if k:
            info.update({'side_'+key:val for key,val in phases(k,None).items()})
        # Combine the work in a single repetition before taking any medians.
        def cost(p): return p['prove_ms']+p['pack_ms']
        main=cost(m)
        side=cost(k) if k else 0
        total=main+side+r['prepare_ms']
        v=sum(p['verify_ms'] for p in proofs)
        sizes={key:sum(p[key] for p in proofs) for key in ('proof_bytes','pcs_bytes','other_bytes','committed_bits')}
        rows.append(dict(solve=r['solve_ms'],prepare=r['prepare_ms'],main=main,side=side,from_frames=total,
                         end_to_end=r['solve_ms']+total,verify=v,main_verify=m['verify_ms'],
                         side_verify=k['verify_ms'] if k else 0,extra_public=r['public_bytes_extra'],
                         bytes_plus_public=sizes['proof_bytes']+r['public_bytes_extra'],
                         main_bits=m['committed_bits'],main_proof=m['proof_bytes'],
                         **sizes,**info))
    assert len(set(x[0] for x in hashes))==8
    return dict(mode=name,n=n,threads=t,calls=186*n,rows=hashes[0][-1],peak_rss_B=rss,**summarize(rows)),hashes,rows

def applications():
    results,samples=[],{}
    for n in [16,256]:
        ref=None
        for t in [1,10]:
            for name in APP:
                out,hashes,rows=app(name,n,t)
                if ref is None: ref=hashes
                assert ref==hashes
                results.append(out)
                samples[f'{name}_{n}_{t}']=rows
                print(name,n,t,*[round(out[k],2) for k in ['solve','main','side','from_frames','end_to_end','verify','proof_bytes']])
    save('application',results,samples)

def ram(name,n,t):
    stem=f'ram-{name}_{n}_{t}'
    d,log,rss=read(stem)
    assert d['backend']==name and d['n']==n and d['threads']==t and d['cells']==1024
    assert d['rounds']==24 and d['worker_words']==34 and d['rows_per_update']==1891
    logs=re.split(r'^RUN \d+\n',log,flags=re.M)[1:]
    assert len(d['runs'])==len(logs)==8
    rows,hashes=[],[]
    for i,(r,trace) in enumerate(zip(d['runs'],logs)):
        verify(r)
        assert r['run']==i and r['tampering_checks']==(3 if i==0 else 0)
        dim=18 if n==4096 else 22
        if name=='flock':
            cfg=r['pcs']
            assert cfg['m']==dim+7 and cfg['profile']=='fast' and cfg['log_inv_rate']==1 and cfg['log_batch_size']==6
        else:
            assert r['stack']==dim and r['words']==38*n+1
        hashes.append((r['trace_hash'],r['output_hash']))
        if i==0: continue
        info=phases(r,trace)
        cost=r['pack_ms']+r['prove_ms']
        rows.append(dict(witness=r['witness_ms'],from_frames=cost,end_to_end=r['witness_ms']+cost,
                         us_per_update=cost*1000/n,verify=r['verify_ms'],proof_bytes=r['proof_bytes'],
                         pcs_bytes=r['pcs_bytes'],other_bytes=r['other_bytes'],bits_per_update=r['committed_bits']/n,
                         **info))
    assert len(set(hashes))==8
    return dict(mode=name,n=n,threads=t,peak_rss_B=rss,**summarize(rows)),hashes,rows

def stateful():
    results,samples=[],{}
    for n in [4096,65536]:
        ref=None
        for t in [1,10]:
            for name in ['rmfe16','rs64','flock']:
                out,hashes,rows=ram(name,n,t)
                if ref is None: ref=hashes
                assert ref==hashes
                results.append(out)
                samples[f'{name}_{n}_{t}']=rows
                print(name,n,t,*[round(out[k],2) for k in ['witness','from_frames','end_to_end','verify','proof_bytes']])
    save('ram',results,samples)

if __name__=='__main__':
    mixers()
    stateful()
    applications()
    proofs=bad=processes=runs=0
    for p in sorted(RAW.glob('*.rss.json')):
        d=load(RAW/(p.name[:-9]+'.json'))
        processes+=1
        for r in ([d['warmup']] if 'warmup' in d else [])+d['runs']:
            runs+=1
            bad+=r.get('tampering_checks',0)
            for item in (r.get('main',r),r.get('keccak')):
                if item:
                    assert item['verified']
                    proofs+=1
                    bad+=len(item.get('rejected') or [])
    summary=dict(processes=processes,runs_including_warmups=runs,verified=proofs,rejected_tampering=bad)
    print(summary)
    assert (processes,runs,proofs,bad)==(56,448,544,108)
    (RAW/'checks.json').write_text(json.dumps(summary,indent=2)+'\n')
