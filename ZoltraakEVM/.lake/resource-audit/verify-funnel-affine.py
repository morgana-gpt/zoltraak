from pathlib import Path
import json
folder=Path(__file__).resolve().parent
circuits=json.loads((folder/'funnel-candidates.json').read_text())
ONE=1<<512
for definition in circuits:
 net=definition['circuit'];needed=set(net['outputs'])
 for i in range(len(net['gates'])-1,-1,-1):
  if net['inputBits']+i not in needed:continue
  gate=net['gates'][i]
  if 'xor'in gate:needed.update(gate['xor'].values())
  elif 'and'in gate:needed.update(gate['and'].values())
 for offset in range(32):
  wires=[1<<i for i in range(512)]+[ONE if (offset>>i)&1 else 0 for i in range(64)]
  for i,gate in enumerate(net['gates']):
   if net['inputBits']+i not in needed:wires.append(None);continue
   if 'constant'in gate:value=ONE if gate['constant']['value']else 0
   else:
    kind='xor'if'xor'in gate else'and';left=wires[gate[kind]['left']];right=wires[gate[kind]['right']]
    if kind=='xor':value=left^right
    elif left in [0,ONE]:value=right if left==ONE else 0
    elif right in [0,ONE]:value=left if right==ONE else 0
    else:raise AssertionError(('nonlinear data gate',definition['name'],offset,i))
   wires.append(value)
  for bit,wire in enumerate(net['outputs']):
   position=256+bit-8*offset
   expected=1<<(position-256 if position>=256 else 256+position)
   assert wires[wire]==expected,(definition['name'],offset,bit)
print(json.dumps({'expressions':len(circuits),'byte_offsets':32,'free_data_bits':512,'symbolic_affine_routing_identity':True},indent=2))
