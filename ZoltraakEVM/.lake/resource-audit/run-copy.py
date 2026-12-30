from pathlib import Path
import json,subprocess
folder=Path(__file__).resolve().parent
root=folder.parents[2]
binary=root/'tools/evm-components/target/debug/evm-components'
def memory_word(namespace,owner,index,seed=0):
 data=bytes((seed+index*32+i)%256 for i in range(32))
 integer=int.from_bytes(data,'big')
 return dict(namespace=namespace,owner=owner,index=index,timestamp=0,value=[(integer>>(64*i))&((1<<64)-1)for i in range(4)])
def job(source=0,target=0,length=64,valid=None,namespace=2,owner=11,target_owner=22,memory=None):
 if valid is None:valid=length
 if memory is None:memory=[memory_word(namespace,owner,i)for i in range(5)]
 return dict(run=7,token=8,clock=10,source_namespace=namespace,source_owner=owner,source_address=source,target_owner=target_owner,target_address=target,byte_count=length,valid_bytes=valid,memory=memory)
cases={
 'empty':job(length=0,memory=[]),
 'aligned':job(),
 'unaligned_1':job(source=1),
 'unaligned_31':job(source=31),
 'fragments_and_bulk':job(source=7,target=5,length=70),
 'padded_fragments':job(source=7,target=5,length=100,valid=50),
 'full_then_zero_bulk':job(length=96,valid=32),
 'right_overlap':job(source=0,target=8,length=64,namespace=0,owner=22),
 'aligned_right_overlap':job(source=0,target=32,length=96,namespace=0,owner=22),
 'left_overlap':job(source=8,target=0,length=80,namespace=0,owner=22),
 'same_address':job(source=0,target=0,length=64,namespace=0,owner=22),
 'high_source_owner':job(source=(1<<64)-96,length=64,owner=(1<<64)-1,target_owner=(1<<64)-2,memory=[memory_word(2,(1<<64)-1,(1<<59)-3+i)for i in range(3)]),
 'high_target_index':job(target=(1<<26)-96,length=64),
 'raw_code':job(source=31,length=64,namespace=5),
}
def byte_map(memory):
 result={}
 for word in memory:
  value=sum(limb<<(64*i)for i,limb in enumerate(word['value']))
  for offset,value in enumerate(value.to_bytes(32,'big')):
   result[(word['namespace'],word['owner'],word['index']*32+offset)]=value
 return result
results=[]
for label,request in cases.items():
 path=folder/'copy-job.json';path.write_text(json.dumps(request))
 execution=subprocess.run([str(binary),str(folder/'copy-current.json'),'copy',str(path)],text=True,capture_output=True)
 if execution.returncode:raise RuntimeError((label,execution.stderr))
 report=json.loads(execution.stdout)
 initial=byte_map(request['memory']);final=byte_map(report['final_memory'])
 snapshot=dict(initial)
 for i in range(request['byte_count']):
  snapshot[(0,request['target_owner'],request['target_address']+i)]=(initial.get((request['source_namespace'],request['source_owner'],request['source_address']+i),0)if i<request['valid_bytes']else 0)
 for key,value in final.items():assert value==snapshot.get(key,0),(label,key,value,snapshot.get(key,0))
 expected=(request['target_address']%32+request['byte_count']+31)//32 if request['byte_count']else 0
 assert report['completion']==[6,request['run'],request['token'],request['clock']+expected],(label,report['completion'])
 full=sum(v for k,v in report['visits'].items()if k.startswith('copy_full_'))
 batches=sum(v for k,v in report['visits'].items()if k.startswith('copy_slice_bulk_'))
 results.append(dict(case=label,backward=report['backward'],visits=report['visits'],target_words=expected,saved_tuple_words=8*full+8*batches,byte_update_checked=True))
path.unlink()
print(json.dumps({'cases':results,'exact_local_equations_and_permutation_boundaries_checked':True},indent=2))
