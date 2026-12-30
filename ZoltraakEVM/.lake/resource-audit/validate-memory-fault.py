from pathlib import Path
import json
folder=Path(__file__).resolve().parent
baseline={row['name']:row for row in json.loads((folder/'memory-opcode-candidates.json').read_text())}
current={row['name']:row for row in json.loads((folder/'memory-opcodes-current.json').read_text())}
def execute(definition, words):
 circuit=definition['circuit'];bits=[(word>>bit)&1 for word in words for bit in range(64)]
 assert len(bits)==circuit['inputBits']
 assert not any(bits[index]for index in definition['zeroInputs'])
 for gate in circuit['gates']:
  if 'constant' in gate: value=int(gate['constant']['value'])
  elif 'xor' in gate:value=bits[gate['xor']['left']]^bits[gate['xor']['right']]
  elif 'and' in gate:value=bits[gate['and']['left']]&bits[gate['and']['right']]
  else:raise ValueError(gate)
  bits.append(value)
 outputs=[bits[index]for index in circuit['outputs']]
 assert not any(outputs[index]for index in definition['zeroOutputs'])
 return [sum(outputs[start+bit]<<bit for bit in range(64))for start in range(0,len(outputs),64)]
def limbs(data):
 integer=int.from_bytes(data,'big');return [(integer>>(64*i))&((1<<64)-1)for i in range(4)]
def data(words):return sum(word<<(64*i)for i,word in enumerate(words)).to_bytes(32,'big')
def fixture(opcode,offset,growth,seed):
 size=1 if opcode=='MSTORE8'else 32;required=(96+offset+size+31)//32
 old=100 if growth==0 else required-1 if growth==1 else 0
 cost=(3*required+required*required//512)-(3*old+old*old//512)if growth else 0
 first=bytes((seed+i)%256 for i in range(32));second=bytes((seed+32+i)%256 for i in range(32));value=bytes((seed+128+i)%256 for i in range(32))
 words=[7,11,13,100,0,100000,4,1]+limbs(bytes([1])+bytes(31))+[96+offset,0,0,0]+limbs(value)+limbs(first)+limbs(second)+[1,1,1,1,1,0,old,99997-cost]
 return words,first,second,value
faults={row['name']:row for row in json.loads((folder/'memory-fault.json').read_text())}
count=0
for opcode,hexvalue in [('MLOAD','51'),('MSTORE','52'),('MSTORE8','53')]:
 for offset in range(32):
  for seed in [0,121]:
   for outcome in ['next_undefined','base_gas','stack','expansion_oog']:
    words,first,second,value=fixture(opcode,offset,0,seed)
    words[8:12]=limbs(bytes([254])+bytes(31))
    words.extend([100,0])
    if outcome=='base_gas':words[5]=2;words[35]=0
    elif outcome=='stack':words[6]=0;words[35]=0
    elif outcome=='expansion_oog':
     required=(96+offset+(1 if opcode=='MSTORE8'else 32)+31)//32
     words[5]=3;words[34]=0;words[35]=0;words[36]=required;words[37]=1
    name=f'opcode_{opcode}_0x{hexvalue}_pessimistic'
    oldname=f'opcode_{opcode}_0x{hexvalue}_baseline_pessimistic'
    actual=execute(faults[name],words)
    assert actual==execute(faults[oldname],words),(name,offset,seed,outcome)
    count+=1
print(json.dumps({'pessimistic_inputs':count,'all_32_byte_offsets':True,'next_undefined_base_gas_stack_and_expansion_failures':True,'baseline_outputs_and_local_guards_checked':True},indent=2))
