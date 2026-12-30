from pathlib import Path
import json
folder=Path(__file__).resolve().parent
baseline={row['name']:row for row in json.loads((folder/'memory-candidates.json').read_text())}
current={row['name']:row for row in json.loads((folder/'memory-current.json').read_text())}
def execute(definition, words):
 circuit=definition['circuit']
 bits=[(word>>bit)&1 for word in words for bit in range(64)]
 assert len(bits)==circuit['inputBits']
 for gate in circuit['gates']:
  if 'constant' in gate: value=int(gate['constant']['value'])
  elif 'xor' in gate:
   value=bits[gate['xor']['left']]^bits[gate['xor']['right']]
  elif 'and' in gate:
   value=bits[gate['and']['left']]&bits[gate['and']['right']]
  else: raise ValueError(gate)
  bits.append(value)
 outputs=[bits[index] for index in circuit['outputs']]
 return [sum(outputs[start+bit]<<bit for bit in range(min(64,len(outputs)-start)))for start in range(0,len(outputs),64)]
for word in range(512):
 assert execute(current['memory_square_remainder'],[word])==[(word*word)%512],word
for word in range(512):
 for name in ['memory_square_candidate_0','memory_square_candidate_1','memory_square_candidate_2']:
  assert execute(baseline[name],[word])==[(word*word)%512],(name,word)
count=0
for old in [0,1,255,256,511,512,1023,1024,1048575,2097151]:
 for increase in [0,1,2,16]:
  extent=min(2097151,old+increase)
  for gas in [0,3,4294967295]:
   offset=max(0,32*extent-1)
   length=int(extent!=0)
   words=[gas,old,offset,0,0,0,length,0,0,0]
   for name in ['memory_grow','memory_quote']:
    assert execute(current[name],words)==execute(baseline[name],words),(name,words)
   count+=1
for old in [0,1,255,256,511,512,1023,1024,1048575,2097150]:
 for gas in [0,3,4294967295]:
  words=[gas,old,old+1]
  assert execute(current['memory_grow_one'],words)==execute(baseline['memory_grow_one'],words),words
  count+=1
for gas in [0,4294967295]:
 words=[gas,512]+[2**64-1]*4+[0]*4
 assert execute(current['memory_quote'],words)==execute(baseline['memory_quote'],words),words
 count+=1
print(json.dumps({'square_domain':512,'baseline_square_candidates':3,'memory_boundary_inputs':count,'netlist_outputs_identical':True},indent=2))
