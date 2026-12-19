#!/usr/bin/env python3
"""Authenticate supplied prestate rows only; does not execute or validate the block."""
import collections,hashlib,json,pathlib,resource,sys,time,traceback
resource.setrlimit(resource.RLIMIT_AS,(1<<30,1<<30))
import argparse
_parser=argparse.ArgumentParser(description=__doc__)
_parser.add_argument('--artifacts',type=pathlib.Path,required=True)
HERE=_parser.parse_args().artifacts.resolve()
HELPERS=pathlib.Path(__file__).resolve().parents[1];sys.path.insert(0,str(HELPERS))
from audit_block_input import NodeDatabase,decode_rlp,EMPTY_TRIE_ROOT,EMPTY_CODE_HASH
from eth_encoding import keccak,rlp
start=time.time();stage='load';context={};checked=[]
try:
 reth=json.loads((HERE/'reth-26235159-candidate.json').read_text());zeg=json.loads((HERE/'zeg-26235159-account-slot-candidates-v2.json').read_text())
 root=bytes.fromhex(json.loads((HERE/'reth-26235159-inventory.json').read_text())['parent_state_root'][2:])
 stage='all node preimages';print('hashing supplied raw trie nodes',flush=True)
 db=NodeDatabase([reth['execution_witness']['state']]);print('nodes hashed',len(db.nodes),flush=True)
 assert root in db.nodes
 stage='account and slot paths'
 for i,a in enumerate(zeg['accounts']):
  context={'account':a['address']};address=bytes.fromhex(a['address'][2:]);key=keccak(address)
  assert '0x'+key.hex()==a['trie_key']
  value=db.lookup(root,key)
  if value is None:
   nonce,balance,storage_root,code_hash=0,0,EMPTY_TRIE_ROOT,EMPTY_CODE_HASH
  else:
   fields=decode_rlp(value);assert len(fields)==4 and all(isinstance(v,bytes) for v in fields)
   nonce,balance=int.from_bytes(fields[0],'big'),int.from_bytes(fields[1],'big');storage_root,code_hash=fields[2:]
   assert len(storage_root)==32 and len(code_hash)==32
  assert nonce==a['nonce'] and balance==int(a['balance'],16) and code_hash.hex()==a['code_hash'][2:]
  slots=[]
  for s in a['storage']:
   context={'account':a['address'],'slot':s['slot']};position=bytes.fromhex(s['slot'][2:]);slotkey=keccak(position)
   assert '0x'+slotkey.hex()==s['trie_key']
   rawvalue=db.lookup(storage_root,slotkey);actual=int.from_bytes(decode_rlp(rawvalue),'big') if rawvalue is not None else 0
   assert actual==int(s['value'],16)
   slots.append({'slot':s['slot'],'value':hex(actual),'exists':rawvalue is not None})
  checked.append({'address':a['address'],'exists':value is not None,'nonce':nonce,'balance':hex(balance),'code_hash':'0x'+code_hash.hex(),'storage_root':'0x'+storage_root.hex(),'storage':slots})
  if i%200==0:print('authenticated accounts',i+1,flush=True)
 stage='code hashes';context={};print('hashing code images',flush=True)
 codes={keccak(bytes.fromhex(c[2:])):c for c in reth['execution_witness']['codes']}
 required={bytes.fromhex(a['code_hash'][2:]) for a in checked if bytes.fromhex(a['code_hash'][2:])!=EMPTY_CODE_HASH}
 by_address={a['address']:a for a in checked}
 direct_targets=set()
 for rawtx in reth['raw_signed_transactions']:
  tx=bytes.fromhex(rawtx[2:]);kind=0 if tx[0]>=0xc0 else tx[0];f=decode_rlp(tx if kind==0 else tx[1:]);destination=f[3] if kind==0 else f[4] if kind==1 else f[5]
  if destination:direct_targets.add('0x'+destination.hex())
 missing=[{'address':a['address'],'code_hash':a['code_hash']} for a in checked if bytes.fromhex(a['code_hash'][2:]) in required-set(codes)]
 missing_direct=[a for a in missing if a['address'] in direct_targets]
 assert not missing_direct, 'missing nonempty prestate direct transaction-target code'
 missing_direct_accounts=direct_targets-set(by_address)
 assert not missing_direct_accounts, 'direct target account not in authenticated row inventory'
 stage='wire commitment roots';context={};print('checking transaction/withdrawal indexed roots',flush=True)
 from audit_block_input import indexed_root
 header=decode_rlp(bytes.fromhex(reth['raw_header_rlp'][2:]));block=decode_rlp(bytes.fromhex(reth['raw_block_rlp'][2:]))
 assert indexed_root([bytes.fromhex(t[2:]) for t in reth['raw_signed_transactions']])==header[4]
 assert indexed_root([rlp(w) for w in block[3]])==header[16]
 status='passed'
 result={'status':status,'scope':'authenticated supplied prestate paths and available code hashes; direct prestate target code availability; signed-wire transaction/withdrawal commitments; no signatures/EVM/proof verification',
 'block_number':26235159,'parent_state_root':'0x'+root.hex(),'unique_raw_node_preimages':len(db.nodes),'accounts':len(checked),
 'existent_accounts':sum(a['exists'] for a in checked),'authenticated_absent_accounts':sum(not a['exists'] for a in checked),
 'storage_rows':sum(len(a['storage']) for a in checked),'code_images':len(codes),'nonempty_initial_code_hashes':len(required),'available_initial_code_hashes':len(required & set(codes)),'unprovided_initial_code_hashes':len(required-set(codes)),'unprovided_initial_code_accounts':missing,'direct_transaction_targets':len(direct_targets),'direct_target_prestate_codes_available':True,
 'transaction_root_verified':True,'withdrawals_root_verified':True,'duration_seconds_observation':time.time()-start}
 authenticated={'schema_version':1,'scope':result['scope'],'parent_state_root':'0x'+root.hex(),'accounts':checked,'code_images':{'0x'+h.hex():c for h,c in codes.items()},'unprovided_initial_code_accounts':missing,'code_rule':'missing requested code remains an error; no empty-code substitution','source_reth_candidate_sha256':hashlib.sha256((HERE/'reth-26235159-candidate.json').read_bytes()).hexdigest(),'source_zeg_candidate_sha256':hashlib.sha256((HERE/'zeg-26235159-account-slot-candidates-v2.json').read_bytes()).hexdigest()}
 b=(json.dumps(authenticated,separators=(',',':'))+'\n').encode();dest=HERE/'authenticated-prestate-26235159-v2.json';dest.write_bytes(b)
 result['authenticated_prestate']={'path':str(dest),'bytes':len(b),'sha256':hashlib.sha256(b).hexdigest()}
except Exception:
 result={'status':'failed','stage':stage,'context':context,'accounts_checked':len(checked),'error':traceback.format_exc(),'scope':'no acceptance beyond explicitly completed checks'}
(HERE/'prestate-authentication-report-v2.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2),flush=True)
if result['status']!='passed':sys.exit(1)
