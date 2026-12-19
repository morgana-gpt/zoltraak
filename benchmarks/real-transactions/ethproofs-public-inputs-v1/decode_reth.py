#!/usr/bin/env python3
"""Bounded data-only decoding; no EVM execution, signature/MPT verification or proof."""
import collections,hashlib,json,pathlib,resource,struct,sys
resource.setrlimit(resource.RLIMIT_AS,(512<<20,512<<20))
import argparse
_parser=argparse.ArgumentParser(description=__doc__)
_parser.add_argument('--artifacts',type=pathlib.Path,required=True)
HERE=_parser.parse_args().artifacts.resolve()
HELPERS=pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0,str(HELPERS))
from audit_block_input import decode_rlp
from eth_encoding import keccak,rlp
P=HERE/'mainnet_26235159_532_57_zec_reth.bin'
raw=P.read_bytes()
assert hashlib.sha256(raw).hexdigest()=='8469643b31ccd59bb5d85583561344410dd92d1d79d7028b1de195c424679602'
def frame(raw,offset):
 n=struct.unpack_from('<Q',raw,offset)[0];offset+=8;end=offset+n
 assert n<=16<<20 and end<=len(raw)
 padded=(end+7)//8*8;assert not any(raw[end:padded])
 return raw[offset:end],padded
def vu(buf,p):
 tag=buf[p];p+=1
 if tag<251:return tag,p
 assert tag in (251,252,253)
 size={251:2,252:4,253:8}[tag];end=p+size;assert end<=len(buf)
 value=int.from_bytes(buf[p:end],'little');assert value>={251:251,252:1<<16,253:1<<32}[tag]
 return value,end
def bs(buf,p):
 n,p=vu(buf,p);end=p+n;assert n<=16<<20 and end<=len(buf)
 return buf[p:end],end
public,p=frame(raw,0);witness,end=frame(raw,p);assert end==len(raw)
block_raw,b=bs(public,0);block=decode_rlp(block_raw)
assert len(block)==4 and len(block[0])==21 and len(block[1])==532
header=block[0];header_raw=rlp(header);number=int.from_bytes(header[8],'big');gas=int.from_bytes(header[10],'big')
assert number==26235159 and gas==57734946
blockhash='0x'+keccak(header_raw).hex();assert blockhash=='0xef2d2364841157023002e46411735a80b93c21c68aaf3f5f45118d4aa6ce3ef3'
fields={};q=0
for field in ['state','codes','keys','headers']:
 count,q=vu(witness,q);assert count<200000
 items=[]
 for _ in range(count):
  item,q=bs(witness,q);items.append(item)
 fields[field]=items
assert q==len(witness)
headers=[decode_rlp(x) for x in fields['headers']]
parent_candidates=[(h,x) for h,x in zip(headers,fields['headers']) if int.from_bytes(h[8],'big')==number-1]
assert len(parent_candidates)==1
parent,parentraw=parent_candidates[0];assert keccak(parentraw)==header[0]
transactions=[rlp(t) if isinstance(t,list) else t for t in block[1]]
summary={'scope':'public published input data decoded; no execution, signatures, MPT authentication or proof verification',
 'input':{'path':str(P),'bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest()},
 'block_number':number,'block_hash':blockhash,'gas_used':gas,'gas_limit':int.from_bytes(header[9],'big'),'transaction_count':len(transactions),
 'transaction_types':dict(collections.Counter('legacy' if t[0]>=0xc0 else str(t[0]) for t in transactions)),
 'withdrawal_count':len(block[3]),'target_state_root':'0x'+header[3].hex(),'parent_state_root':'0x'+parent[3].hex(),
 'header_fields':len(header),'raw_block_rlp_bytes':len(block_raw),'public_frame_bytes':len(public),'opaque_chain_config_and_keys_bytes':len(public)-b,'witness_frame_bytes':len(witness),
 'witness':{f:{'count':len(v),'payload_bytes':sum(map(len,v))} for f,v in fields.items()},
 'plaintext_key_lengths':dict(collections.Counter(map(len,fields['keys']))),
 'ancestor_header_numbers':[int.from_bytes(h[8],'big') for h in headers],
 'helper_files':{str(HELPERS/n):hashlib.sha256((HELPERS/n).read_bytes()).hexdigest() for n in ['audit_block_input.py','eth_encoding.py']},
 'sha256':{'raw_block_rlp':hashlib.sha256(block_raw).hexdigest(),'target_header_rlp':hashlib.sha256(header_raw).hexdigest(),'parent_header_rlp':hashlib.sha256(parentraw).hexdigest()}}
candidate={'schema_version':1,'scope':summary['scope'],'block_hash':blockhash,'raw_block_rlp':'0x'+block_raw.hex(),'raw_header_rlp':'0x'+header_raw.hex(),
 'raw_signed_transactions':['0x'+t.hex() for t in transactions],'execution_witness':{f:['0x'+x.hex() for x in v] for f,v in fields.items()},
 'opaque_reth_public_trailing_bincode':'0x'+public[b:].hex(),'source_input_sha256':summary['input']['sha256']}
dest=HERE/'reth-26235159-candidate.json';encoded=(json.dumps(candidate,separators=(',',':'))+'\n').encode();dest.write_bytes(encoded)
summary['candidate_json']={'path':str(dest),'bytes':len(encoded),'sha256':hashlib.sha256(encoded).hexdigest()}
(HERE/'reth-26235159-inventory.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps(summary,indent=2))
