"""Audit the three layouts on the same statements and calculate paired statistics."""
from pathlib import Path
import json,csv,math
from statistics import median as med
root=Path(__file__).resolve().parent
raw=root/'raw'
import sys
domain=len(sys.argv)>1 and sys.argv[1]=='domain'
prefix='domain-' if domain else ''
rows=[]
summary={}
expected=None
modes=('base','wide' if domain else 'order','share')
for n in ((176,1400) if domain else (176,256,1300,1400)):
    result=json.loads((raw/f'{prefix}{n}.json').read_text())
    rss=json.loads((raw/f'{prefix}{n}.rss.json').read_text())
    assert rss['exit_status']==0
    if expected is None: expected=result['program']
    assert expected==result['program']
    records=result['runs']
    assert len(records)==24
    data={}
    for i in range(8):
        for j in range(3):
            a=records[i*3+j]
            assert a['n']==n and a['threads']==10 and a['verified'] and a['run']==i
            assert a['mode']==modes[(i+j)%3] and a['order']==j and a['rates'][0]==1
            assert a['live_words']+a['zero']+a['aliased']==25769*n+5
            assert 0<a['live_words']<=a['committed_words']<=1<<a['stack']
            s=(186*n)&(170*n)
            f=((186*n)&(16*n))&~s
            if a['mode'] in ['share','wide']:
                assert a['zero']==14*s and a['aliased']==32*s+33*f
            else: assert a['zero']==a['aliased']==0
            assert math.isclose(a['sum'],a['solve']+a['pack']+a['prove'])
            for metric,span in [('commit','Tiled commitment'),('prefix','Tiled paired Keccak rounds 11 through 1'),('tiling','Initial tiling'),('pcs_open','Tiled PCS opening')]:
                a[metric]=a['profile'][span][1]
            a['wire_proxy']=a['proof_bytes']+a['header_bincode']
            if i: data.setdefault(a['mode'],[]).append(a)
    summary[n]={}
    if domain:
        for b,w,s in zip(data['base'],data['wide'],data['share']):
            assert b['stack']==w['stack']==s['stack']+1
            assert s['live_words']==w['live_words'] and s['tiles']==w['tiles']
    for mode in modes:
        rs=data[mode]
        out={k:med([r[k] for r in rs]) for k in rs[0] if k not in ('run','order','profile','verified','queries','rates','mode')}
        rows.append(dict(mode=mode,**out))
        summary[n][mode]=out
        print(n,mode,*[round(out[k],2) for k in ('pack','commit','prefix','tiling','pcs_open','prove','sum','verify','tiles','proof_bytes','header_bincode','wire_proxy')])
    for mode in modes[:2]:
        ref=summary[n][mode]
        new=summary[n]['share']
        paired=[a['sum']-b['sum'] for a,b in zip(data[mode],data['share'])]
        diff={k:100*(1-new[k]/ref[k]) for k in ['sum','prove','live_words','committed_words','wire_proxy']}
        diff.update(wins=sum(x>0 for x in paired),paired_median_delta=med(paired),paired_ms=paired)
        summary[n]['vs_'+mode]=diff
        print('vs',mode,*[round(x,3) for x in list(diff.values())[:-1]])
with (root/(prefix+'medians.csv')).open('w',newline='') as f:
    w=csv.DictWriter(f,fieldnames=rows[0].keys(),lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
(raw/(prefix+'summary.json')).write_text(json.dumps(summary,indent=2)+'\n')
