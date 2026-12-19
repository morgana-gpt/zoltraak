#!/usr/bin/env python3
"""Inspect the pinned ZEG0-v13 data stream without executing the block."""
import collections,hashlib,json,pathlib,resource,struct
resource.setrlimit(resource.RLIMIT_AS,(512<<20,512<<20))
import argparse
_parser=argparse.ArgumentParser(description=__doc__)
_parser.add_argument('--artifacts',type=pathlib.Path,required=True)
HERE=_parser.parse_args().artifacts.resolve()
P=HERE/'mainnet_26235159_532_57_zec_ziskethone.bin';raw=P.read_bytes()
assert hashlib.sha256(raw).hexdigest()=='fdcd80387312861ae17997f8852f46c7e26217a28ba3d0c4aaf3044510a9f09c'
frame_size=struct.unpack_from('<Q',raw)[0];data=raw[8:];assert frame_size==len(data)
assert data[:4]==b'ZEG0' and struct.unpack_from('<I',data,4)[0]==13
p=24

def take(n):
 global p
 assert 0<=n<=16<<20 and p+n<=len(data)
 b=data[p:p+n];p+=n;return b

def u():return int.from_bytes(take(8),'little')
def aligned(n):
 b=take(n);pad=take((-n)%8);assert not any(pad);return b

def nibs():
 n=u();assert n<=64;b=aligned((n+1)//2)
 assert not(n%2) or b[-1]&15==0
 return tuple(v for x in b for v in (x>>4,x&15))[:n]

ci=take(376)
def ciu(at):return int.from_bytes(ci[at:at+8],'little')
assert ciu(56)==26235159 and ciu(336)==7
withdrawals=[]
for _ in range(ciu(216)):
 row=take(48);assert not any(row[36:40])
 withdrawals.append([int.from_bytes(row[:8],'little'),int.from_bytes(row[8:16],'little'),row[16:36].hex(),int.from_bytes(row[40:],'little')])
tx_count=u();assert tx_count==532
transactions=[aligned(u()) for _ in range(tx_count)]
code_count=u();codes=[aligned(u()) for _ in range(code_count)]
ancestor_count=u();assert ancestor_count<=256
ancestors=[take(768) for _ in range(ancestor_count)]
node_limit,account_count,storage_count,first_sorted_account=u(),u(),u(),u()
assert node_limit<=500000 and account_count<=100000 and storage_count<=100000
accounts=[];counts=collections.Counter();seen=0

def node(path,account,depth=0,implicit=None):
 global seen
 assert depth<132 and len(path)<=64
 seen+=1;assert seen<=node_limit
 op=u() if implicit is None else implicit;counts[str(op)]+=1
 if op==0:return
 if op==1:take(32);return
 if op==2:
  suffix=nibs();assert suffix and len(path)+len(suffix)<=64;take(32);return
 if op==3:
  suffix=nibs();assert len(path)+len(suffix)==64
  if account is None:
   address=take(20);assert not any(take(4));balance=take(32);nonce=u();code_hash=take(32);nxt=u();first=u()
   a={'address':'0x'+address.hex(),'balance':'0x'+balance.hex(),'nonce':nonce,'code_hash':'0x'+code_hash.hex(),
      'trie_key':'0x'+bytes((path+suffix)[i]*16+(path+suffix)[i+1] for i in range(0,64,2)).hex(),
      'next_sorted_account':nxt,'first_sorted_storage':first,'storage':[]}
   accounts.append(a);node((),a,depth+1)
  else:
   slot=take(32);value=take(32);nxt=u()
   account['storage'].append({'slot':'0x'+slot.hex(),'value':'0x'+value.hex(),
      'trie_key':'0x'+bytes((path+suffix)[i]*16+(path+suffix)[i+1] for i in range(0,64,2)).hex(),'next_sorted_storage':nxt})
  return
 if op==4:
  assert len(path)<64
  tags=u();assert tags>>32==0
  for child in range(16):
   tag=tags>>(2*child)&3;assert tag in (0,1,2)
   node(path+(child,),account,depth+1,tag if tag<2 else None)
  return
 if op==5:
  suffix=nibs();assert len(path)+len(suffix)==64
  aligned(u());return
 raise ValueError('unknown opcode '+str(op))
node((),None);assert p==len(data)
assert len(accounts)==account_count and sum(len(a['storage']) for a in accounts)==storage_count
reth=json.loads((HERE/'reth-26235159-candidate.json').read_text())
assert transactions==[bytes.fromhex(t[2:]) for t in reth['raw_signed_transactions']]
assert collections.Counter(codes)==collections.Counter(bytes.fromhex(c[2:]) for c in reth['execution_witness']['codes'])
zeg_addresses=set(a['address'] for a in accounts);reth_addresses=set(k for k in reth['execution_witness']['keys'] if len(k)==42)
assert reth_addresses<=zeg_addresses and len(zeg_addresses-reth_addresses)==56
zeg_slots={s['slot'] for a in accounts for s in a['storage']};reth_slots=set(k for k in reth['execution_witness']['keys'] if len(k)==66)
assert reth_slots<=zeg_slots
summary={'scope':'data-format, byte-equality and key-inventory checks only; no signatures, EVM, MPT roots or proof verification',
 'input_path':str(P),'input_sha256':hashlib.sha256(raw).hexdigest(),'format':'ZiskStdin one frame / ZEG0 v13','fork_id':ciu(336),
 'block_number':ciu(56),'gas_limit':ciu(64),'timestamp':ciu(72),'parent_state_root':'0x'+ci[:32].hex(),
 'withdrawals':len(withdrawals),'transactions':len(transactions),'code_images':len(codes),'ancestor_count':len(ancestors),
 'ancestor_numbers':[int.from_bytes(a[472:480],'little') for a in ancestors],
 'declared_node_limit':node_limit,'logical_nodes_walked':seen,'op_counts':dict(counts),'accounts':len(accounts),'storage_rows':storage_count,
 'distinct_slots':len({s['slot'] for a in accounts for s in a['storage']}),'transactions_byte_identical_to_reth':True,'codes_multiset_identical_to_reth':True,
 'reth_plaintext_keys_subset_of_zeg':True,'additional_zeg_accounts':len(zeg_addresses-reth_addresses),'additional_zeg_distinct_slots':len(zeg_slots-reth_slots),'all_bytes_consumed':True}
fields={'schema_version':1,'scope':summary['scope'],'block_number':ciu(56),'parent_state_root':summary['parent_state_root'],'accounts':accounts,
 'withdrawals':withdrawals,'ancestor_structs':['0x'+a.hex() for a in ancestors],'source_input_sha256':summary['input_sha256']}
b=(json.dumps(fields,separators=(',',':'))+'\n').encode();dest=HERE/'zeg-26235159-account-slot-candidates-v2.json';dest.write_bytes(b)
summary['account_slot_candidate']={'path':str(dest),'bytes':len(b),'sha256':hashlib.sha256(b).hexdigest()}
(HERE/'zeg-26235159-inventory-v2.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary,indent=2))
