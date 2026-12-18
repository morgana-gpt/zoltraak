#!/usr/bin/env python3
"""Bounded, pinned real-transaction corpus extraction; no EVM replay or proving."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import re
import urllib.request
from eth_encoding import envelope_record,hex_bytes,keccak,number
from rdb_strings import strings

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[1]
SCROLL={'repo':'scroll-tech/zkevm-circuits','commit':'18f5bc268ca11988690c7cf59fc4615372ce99f2','path':'eth-types/src/testdata/trace_v1_5224657.json','bytes':2412013,'sha256':'a3d12469cc91fd0fe740ce5496c23a2ea27777b6295700154fed9d0b8f73c71e','license':'MIT','cap':4<<20}
RSP={'repo':'succinctlabs/rsp-tests','commit':'506351502d7ad101f8d1406877e2663742a2219f','path':'data/dump.rdb','bytes':37392218,'sha256':'6e053034a6ba1e1e99320c610dec9ff1751aac97e587fd251a978ba95e1b75a6','license':'No license file found at this pin; archive is not vendored','cap':40<<20}
CATALOGUE_SHA256='feb634219afc41b02619c0b723b71331cd81c51e2f953d0a96fbe5819d846f3f'
CATALOGUE=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/catalogue-integration-379-v1/catalogue.json')

def digest(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def write_json(path,data):
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(data,sort_keys=True,separators=(',',':'))+'\n')
    return {'path':str(path),'bytes':path.stat().st_size,'sha256':digest(path)}
def fetch(source,path):
    if path.exists() and digest(path)==source['sha256']:return path
    url=f"https://raw.githubusercontent.com/{source['repo']}/{source['commit']}/{source['path']}"
    request=urllib.request.Request(url,headers={'User-Agent':'zoltraak-pinned-corpus-extractor'})
    with urllib.request.urlopen(request,timeout=60) as response:
        size=response.headers.get('Content-Length')
        if size and int(size)>source['cap']:raise ValueError('advertised source exceeds download cap')
        data=response.read(source['cap']+1)
    if len(data)>source['cap'] or len(data)!=source['bytes'] or hashlib.sha256(data).hexdigest()!=source['sha256']:raise ValueError(f"Pinned source size/hash mismatch: {source['repo']}")
    path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data);return path

def available_families(catalogue):
    if digest(catalogue)!=CATALOGUE_SHA256:raise ValueError('Coverage catalogue differs from the explicit canonical379 pin')
    sources=json.loads(catalogue.read_text());available=collections.defaultdict(list)
    for source in sources:
        name=source['name']
        if not name.startswith('opcode_') or any(k in name for k in ['source_fault','completed_next_fault','pessimistic']):continue
        matches=re.findall(r'([A-Z][A-Z0-9]*)_0x([0-9A-Fa-f]{2})',name)
        for mnemonic,_ in matches:available[mnemonic].append(name)
        for prefix,first,last in [('PUSH',1,32),('DUP',1,16),('SWAP',1,16)]:
            if f'{prefix}{first}' in available and any(m==f'{prefix}{last}' for m,_ in matches) and '_to_' in name:
                for i in range(first,last+1):available[f'{prefix}{i}'].append(name)
    return dict(available),{'bodies':len(sources),'sha256':digest(catalogue),'published_commit':'7b35ef7ac4a0484178eb31c2ac3b7c1f8ceb1cb2'}

def call_frames(root):
    yield root
    for child in root.get('calls',[]):yield from call_frames(child)

def extract_scroll(path,out,available):
    block=json.loads(path.read_text());inventory=[];files=[]
    if sum(result['gas'] for result in block['executionResults'])!=number(block['header']['gasUsed']):raise ValueError('recorded transaction gas sum differs from block header')
    for index,(tx,result,state) in enumerate(zip(block['transactions'],block['executionResults'],block['txStorageTraces'])):
        signed=envelope_record(tx);steps=result['structLogs'];counts=collections.Counter(s['op'] for s in steps);calls=list(call_frames(result['callTrace']))
        code=hex_bytes(result['byteCode'])
        if '0x'+keccak(code).hex()!=result['to']['keccakCodeHash']:raise ValueError('target code hash differs')
        root_gas=number(result['callTrace']['gasUsed']);intrinsic=21000+4*signed['calldata_tokens_eip7623']
        if result['gas']!=root_gas+intrinsic:raise ValueError('recorded root gas and intrinsic do not reconcile')
        native=[c for c in calls if number(c.get('to','0x0')) in {*range(1,18),256}]
        nonzero=[c for c in calls[1:] if number(c.get('value','0x0'))!=0]
        vector={'source':SCROLL,'chain_id':block['chainID'],'source_profile':'Scroll mainnet node '+block['version']+'; not Ethereum Osaka','block_header':block['header'],'transaction_index':index,'original_transaction':tx,'signed_envelope':signed,'execution_result':result,'transaction_storage_trace':state,'state_proofs_verified':False,'financial_snapshot_stage':'Preserved raw: deprecated from/to snapshots and tracer prestate are distinct; no transaction-admission state is selected'}
        files.append(write_json(out/f'scroll-5224657-tx{index}.json',vector))
        inventory.append({'source':'Scroll','block':5224657,'transaction_index':index,'hash':signed['transaction_hash'],'type':number(tx['type']),'gas_limit':number(tx['gas']),'recorded_source_transaction_gas':result['gas'],'recorded_root_execution_gas':root_gas,'intrinsic_source_legacy':intrinsic,'osaka_floor_reservation':signed['osaka_calldata_floor_reservation'],'osaka_gas_limit_floor_compatible':number(tx['gas'])>=signed['osaka_calldata_floor_reservation'],'trace_steps':len(steps),'opcode_visits':dict(sorted(counts.items())),'internal_call_frames':len(calls)-1,'call_types_including_root':dict(collections.Counter(c['type'] for c in calls)),'nonzero_internal_value_calls':len(nonzero),'calls_to_our_native_registry':[{'type':c['type'],'to':c['to']} for c in native],'sload_visits':counts['SLOAD'],'sstore_visits':counts['SSTORE'],'keccak_opcode_visits':counts['SHA3'],'trace_operand_snapshots_present':any('stack'in s or 'memory'in s for s in steps),'missing_successful_opcode_families':sorted(set(counts)-available.keys()),'source_family_availability_is_not_complete_replay_support':True,'full_replay_status':'NOT RUN: historical Scroll fork, fee/state/header/root admission adapters required; missing opcode families and CALL/native domains also apply','gas_per_second':None})
    return inventory,files

def merge_proof(accounts,proof):
    address=proof['address'].lower()
    if address not in accounts:accounts[address]=dict(proof,storageProof=[])
    else:
        for field in ['balance','codeHash','nonce','storageHash','accountProof']:
            if accounts[address][field]!=proof[field]:raise ValueError(f'inconsistent proof at one parent state: {address} {field}')
    existing={number(v['key']):v for v in accounts[address]['storageProof']}
    for slot in proof['storageProof']:
        key=number(slot['key'])
        if key in existing and existing[key]!=slot:raise ValueError('inconsistent same-root storage proof')
        existing[key]=slot
    accounts[address]['storageProof']=[existing[k] for k in sorted(existing)]

def extract_rsp(path,out):
    height=18884864;parent=height-1;accounts={parent:{},height:{}};code_values=set();blocks={};methods=collections.Counter()
    for _,key,value in strings(path.read_bytes()):
        parts=key.decode().split(':')
        if len(parts)!=5 or parts[:2]!=['evm','1']:continue
        _,_,number_tag,method,_=parts;methods[method]+=1
        if method=='eth_getProof' and number_tag in [str(parent),str(height)]:merge_proof(accounts[int(number_tag)],json.loads(value))
        elif method=='eth_getCode' and number_tag==str(parent):code_values.add(json.loads(value))
        elif method=='eth_getBlockByNumber':
            block=json.loads(value)
            if not isinstance(block,dict) or 'number'not in block:continue
            n=number(block['number'])
            if n in [parent,height] and (n not in blocks or block.get('transactions') and isinstance(block['transactions'][0],dict)):blocks[n]=block
    if set(blocks)!= {parent,height}:raise ValueError('missing selected full block or parent header')
    if blocks[height]['parentHash']!=blocks[parent]['hash']:raise ValueError('parent header hash link differs')
    code_by_hash={'0x'+keccak(b'').hex():'0x'}
    for code in sorted(code_values):code_by_hash['0x'+keccak(hex_bytes(code)).hex()]=code
    missing_code=sorted({p['codeHash'] for p in accounts[parent].values()}-code_by_hash.keys())
    if missing_code:raise ValueError(f'missing parent-state bytecode for {len(missing_code)} account code hashes')
    transactions=[];inventory=[]
    for index,tx in enumerate(blocks[height]['transactions']):
        if number(tx['transactionIndex'])!=index or number(tx['blockNumber'])!=height or tx['blockHash']!=blocks[height]['hash']:raise ValueError('transaction block/index context differs')
        signed=envelope_record(tx);transactions.append({'index':index,'original_transaction':tx,'signed_envelope':signed})
        target=tx.get('to');account=accounts[parent].get(target.lower()) if target else None
        target_size=(len(code_by_hash[account['codeHash']])-2)//2 if account else None
        inventory.append({'source':'RSP-mainnet','block':height,'transaction_index':index,'hash':signed['transaction_hash'],'type':number(tx.get('type',0)),'gas_limit':number(tx['gas']),'value_wei':str(number(tx['value'])),'to':target,'parent_target_code_bytes':target_size,'calldata_bytes':signed['calldata_bytes'],'calldata_selector':tx['input'][:10] if signed['calldata_bytes']>=4 else None,'access_list_addresses':len(tx.get('accessList') or []),'access_list_storage_keys':sum(len(a['storageKeys']) for a in (tx.get('accessList') or [])),'osaka_floor_reservation':signed['osaka_calldata_floor_reservation'],'osaka_gas_limit_floor_compatible':number(tx['gas'])>=signed['osaka_calldata_floor_reservation'],'recorded_transaction_gas':None,'recorded_execution_gas':None,'opcode_visits':None,'sload_visits':None,'sstore_visits':None,'keccak_opcode_visits':None,'internal_call_frames':None,'prefix_transactions_required':index,'full_replay_status':'NOT RUN: parent-state witness is block-scoped, requires exact original Shanghai execution and preceding transaction prefix; no per-transaction trace or receipt in RPC cache','gas_per_second':None})
    parent_header={k:v for k,v in blocks[parent].items() if k not in ['transactions','uncles','withdrawals']}
    bundle={'source':RSP,'chain_id':1,'source_profile':'Ethereum mainnet historical Shanghai; not Osaka','block':blocks[height],'parent_header':parent_header,'transactions':transactions,'parent_state_account_storage_proofs':accounts[parent],'expected_post_state_account_storage_proofs':accounts[height],'code_by_keccak256':code_by_hash,'all_transaction_hashes_recomputed':True,'all_parent_code_hashes_recomputed':True,'sender_recovery_verified':False,'state_trie_proofs_verified':False,'individual_receipts_present':False,'execution_traces_present':False,'transaction_specific_prestate_available':False,'prefix_rule':'Index zero starts at parent state. Every later transaction requires execution of the exact preceding block prefix; do not treat parent state as its transaction prestate.'}
    file=write_json(out/'rsp-mainnet-18884864.json',bundle)
    first=transactions[0];tx=first['original_transaction']
    first_header={'source_repository':RSP['repo'],'source_commit':RSP['commit'],
        'source_path':RSP['path'],'source_sha256':RSP['sha256'],
        'source_code_repository':'succinctlabs/rsp','source_code_commit':'d2dfebff15a4ea101eab9110a2cf95570ad2b4a1',
        'source_data_license':RSP['license'],'block_number':height,'block_hash':blocks[height]['hash'],
        'block_context':{k:blocks[height].get(k) for k in ['baseFeePerGas','timestamp','gasLimit','gasUsed','number','stateRoot','receiptsRoot','transactionsRoot']},
        'original_transaction':tx,'signed_envelope':first['signed_envelope'],
        'parent_account_proof':accounts[parent][tx['from'].lower()],
        'parent_state_root':parent_header['stateRoot'],'parent_state_trie_proof_verified':False,
        'transaction_index':0,'requires_prior_transactions':False,
        'source_fork':'Shanghai, not Osaka','osaka_full_block_compatibility':'Not asserted; header/system/fork semantics differ'}
    header_file=write_json(out/'rsp-first-header-input.json',first_header)
    summary={'chain_id':1,'block_number':height,'block_hash':blocks[height]['hash'],'source_profile':bundle['source_profile'],'transactions':len(transactions),'recorded_block_gas_used':number(blocks[height]['gasUsed']),'parent_accounts':len(accounts[parent]),'parent_storage_slots':sum(len(p['storageProof']) for p in accounts[parent].values()),'post_accounts':len(accounts[height]),'parent_code_blobs':len(code_by_hash),'individual_receipts_present':False,'execution_traces_present':False,'rpc_methods_in_pinned_mainnet_cache':dict(methods),'bundle':file,'first_header_input':header_file}
    return inventory,summary

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True)
    parser.add_argument('--catalogue',type=Path,default=CATALOGUE)
    parser.add_argument('--skip-mainnet',action='store_true')
    args=parser.parse_args();work=args.work_dir.resolve()
    if work==REPO or REPO in work.parents:raise SystemExit('Generated corpus must be outside the repository')
    work.mkdir(parents=True,exist_ok=True);cache=work/'upstream';cache.mkdir(exist_ok=True);out=work/'extracted'
    available,catalogue=available_families(args.catalogue)
    scroll=fetch(SCROLL,cache/'scroll-trace-v1.json');inventory,files=extract_scroll(scroll,out,available)
    manifest={'sources':[SCROLL],'canonical_source_catalogue':catalogue,'evidence':'Project fixtures and their documented execution/proving input pipelines; no independently verified external cryptographic proof fetched','scroll_vectors':files,'gas_per_second':None,'workload_proofs_run':0}
    if not args.skip_mainnet:
        rsp=fetch(RSP,cache/'rsp-tests.rdb');mainnet,summary=extract_rsp(rsp,out);inventory+=mainnet;manifest['sources'].append(RSP);manifest['rsp_mainnet']=summary
    write_json(work/'inventory.json',inventory);write_json(work/'manifest.json',manifest)
    print(json.dumps({'transactions':len(inventory),'scroll':len(files),'mainnet':manifest.get('rsp_mainnet'),'manifest':str(work/'manifest.json')},indent=2))

if __name__=='__main__':main()
