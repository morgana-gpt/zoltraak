from pathlib import Path
import json,subprocess
root=Path.cwd();audit=root/'ZoltraakEVM/.lake/resource-audit';binary=root/'tools/evm-components/target/debug/evm-components';circuits=audit/'scratch.json'
def job(namespace,count):
 return {'run':9,'namespace':namespace,'owner':37,'limit':2*count+3,'final_clock':500,'words':[{'index':2*i,'timestamp':i+1,'value':[i+1,3*i,0,0]} for i in range(count)]}
valid=[]
for namespace,count in [(0,count)for count in [0,1,7,8,9,15,16,17,23,24,31,32]]+[(namespace,count)for namespace in [3,4,21]for count in [9,24]]:
 payload=job(namespace,count);case=f'{namespace}-{count}';path=audit/f'declaration-{case}.json';path.write_text(json.dumps(payload)+'\n')
 result=subprocess.run([str(binary),str(circuits),'scratch-declarations',str(path)],capture_output=True,text=True)
 if result.returncode:raise RuntimeError((case,result.stderr))
 report=json.loads(result.stdout);expected={'declare_scratch_anchor':1}
 if count//16:expected['declare_scratch_16']=count//16
 if count%16//8:expected['declare_scratch_8']=count%16//8
 if count%8:expected['declare_scratch_1']=count%8
 assert report['visits']==expected,(case,report['visits'],expected)
 assert len(report['initial_memory'])==len(report['final_memory'])==count
 assert all(r[:3]==[1,namespace,37] and r[4:]==[0,0,0,0,0] for r in report['initial_memory'])
 assert report['demand']==[5,namespace,9,37,payload['limit'],500]
 valid.append({'namespace':namespace,'keys':count,'visits':report['visits']})
 path.unlink()
for count in [1,8]:
 payload=job(0,count);payload['limit']=2**64-1;payload['final_clock']=2**64-1;payload['owner']=2**64-1;payload['run']=2**64-2
 for i,word in enumerate(payload['words']):
  word['index']=2**64-2-2*(count-1-i);word['timestamp']=2**64-1
 path=audit/'declaration-u64-boundary.json';path.write_text(json.dumps(payload)+'\n')
 result=subprocess.run([str(binary),str(circuits),'scratch-declarations',str(path)],capture_output=True,text=True)
 assert result.returncode==0,result.stderr
 valid.append({'case':'u64-boundary','keys':count,'visits':json.loads(result.stdout)['visits']});path.unlink()
invalid=[]
for case in ['namespace-20','namespace-high','duplicate','duplicate-across-8-1','duplicate-across-16-8','duplicate-across-8-1-after16','limit','zero-limit','max-key','timestamp','schema']:
 payload=job(0,24 if case=='duplicate-across-16-8'else 25 if case=='duplicate-across-8-1-after16'else 9)
 if case=='namespace-20':payload['namespace']=20
 if case=='namespace-high':payload['namespace']=2**63
 if case=='duplicate':payload['words'][1]['index']=payload['words'][0]['index']
 if case=='limit':payload['words'][-1]['index']=payload['limit']
 if case=='zero-limit':payload['limit']=0
 if case=='max-key':payload['limit']=2**64-1;payload['words'][-1]['index']=2**64-1
 if case in ['duplicate-across-8-1','duplicate-across-8-1-after16']:payload['words'][-1]['index']=payload['words'][-2]['index']
 if case=='duplicate-across-16-8':payload['words'][16]['index']=payload['words'][15]['index']
 if case=='schema':payload['unexpected']=True
 if case=='timestamp':payload['words'][0]['timestamp']=501
 path=audit/f'bad-{case}.json';path.write_text(json.dumps(payload)+'\n')
 result=subprocess.run([str(binary),str(circuits),'scratch-declarations',str(path)],capture_output=True,text=True)
 assert result.returncode!=0,(case,result.stdout)
 invalid.append({'case':case,'rejected':True,'reason':result.stderr.strip()[-180:]})
 path.unlink()
summary={'valid_cases':valid,'invalid_cases':invalid,'local_equations_and_exact_boundary_checked':True}
(audit/'declaration-execution.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps(summary,indent=2))
