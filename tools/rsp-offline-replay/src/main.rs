//! Offline reference execution only; no circuit or Zoltraak proof is produced.
mod resource_advice;
use alloy_consensus::{proofs, Eip658Value, Receipt, ReceiptEnvelope, Transaction, TxEnvelope};
use alloy_eips::{eip2718::{Decodable2718, Encodable2718}, eip4895::Withdrawal};
use alloy_primitives::{keccak256, Address, Bloom, Bytes, B256, U256};
use anyhow::{anyhow, bail, ensure, Context, Result};
use revm::{inspector_handle_register, Database, Evm, EvmContext, Inspector};
use revm::interpreter::{CallInputs, CallOutcome, CreateInputs, CreateOutcome, Interpreter};
use revm::primitives::{AccountInfo, BlockEnv, Bytecode, EvmState, ExecutionResult, SpecId, TxEnv};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, str::FromStr, time::Instant};

const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
const BLOCK: u64 = 18_884_864;
const EXPECTED_GAS: u64 = 4_266_500;
const EMPTY_STORAGE: &str = "0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421";
const MAX_INPUT_BYTES: u64 = 8 << 20;
const MAX_STEPS_RECORDED: usize = 100_000;
const MAX_CALLS_RECORDED: usize = 16_384;
const MAX_NATIVE_BYTES_RECORDED: usize = 4096;

fn sha(bytes: &[u8]) -> String { hex::encode(Sha256::digest(bytes)) }
fn string(v: &Value) -> Result<&str> { v.as_str().ok_or_else(|| anyhow!("expected JSON string: {v}")) }
fn uint(s: &str) -> Result<U256> { U256::from_str(s).map_err(Into::into) }
fn u64v(v: &Value) -> Result<u64> { Ok(uint(string(v)?)?.try_into()?) }
fn addr(v: &Value) -> Result<Address> { Ok(Address::from_str(string(v)?)?) }
fn address_key(a: &Address) -> String { format!("0x{}",hex::encode(a.as_slice())) }
fn hash(v: &Value) -> Result<B256> { Ok(B256::from_str(string(v)?)?) }
fn read_json(path: &PathBuf) -> Result<(Vec<u8>, Value)> {
    ensure!(fs::metadata(path)?.len() <= MAX_INPUT_BYTES, "input exceeds bound");
    let bytes = fs::read(path)?;
    let value = serde_json::from_slice(&bytes)?;
    Ok((bytes, value))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthenticatedParent {
    schema_version: u32,
    bundle_sha256: String,
    parent_state_root: B256,
    target_state_root: B256,
    accounts: BTreeMap<Address, AuthenticatedAccount>,
    bytecode_hashes_verified: bool,
    account_storage_proofs_verified: bool,
    audit_source_commit: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthenticatedAccount {
    exists: bool,
    nonce: String,
    balance: String,
    code_hash: B256,
    storage_root: B256,
    storage_empty_authenticated: bool,
    storage: BTreeMap<B256, String>,
}
#[derive(Clone)]
struct KnownAccount {
    info: AccountInfo,
    slots: BTreeMap<U256, U256>,
    // Only from the checked empty-root sidecar or an execution-created reset.
    complete_empty_base: bool,
}
struct StrictDb {
    accounts: BTreeMap<Address, Option<KnownAccount>>,
    codes: BTreeMap<B256, Bytecode>,
    block_hashes: BTreeMap<u64, B256>,
    reads: BTreeMap<String, u64>,
    touched: BTreeMap<Address, bool>,
    storage_writes: BTreeMap<Address, BTreeMap<U256,U256>>,
    storage_resets: BTreeMap<Address,bool>,
}
impl Database for StrictDb {
    type Error = String;
    fn basic(&mut self, address: Address) -> std::result::Result<Option<AccountInfo>, String> {
        *self.reads.entry("basic".into()).or_default() += 1;
        self.accounts.get(&address).map(|a| a.as_ref().map(|a| a.info.clone()))
            .ok_or_else(|| format!("MISSING_ACCOUNT {address}"))
    }
    fn code_by_hash(&mut self, code_hash: B256) -> std::result::Result<Bytecode, String> {
        *self.reads.entry("code_by_hash".into()).or_default() += 1;
        self.codes.get(&code_hash).cloned().ok_or_else(|| format!("MISSING_CODE {code_hash}"))
    }
    fn storage(&mut self, address: Address, index: U256) -> std::result::Result<U256, String> {
        *self.reads.entry("storage".into()).or_default() += 1;
        match self.accounts.get(&address) {
            Some(Some(a)) => a.slots.get(&index).copied().or_else(|| a.complete_empty_base.then_some(U256::ZERO))
                .ok_or_else(|| format!("MISSING_SLOT {address} {index:#x}")),
            Some(None) => Ok(U256::ZERO), // Explicit authenticated or execution-deleted absence.
            None => Err(format!("MISSING_STORAGE_ACCOUNT {address}")),
        }
    }
    fn block_hash(&mut self, number: u64) -> std::result::Result<B256, String> {
        *self.reads.entry("block_hash".into()).or_default() += 1;
        self.block_hashes.get(&number).copied().ok_or_else(|| format!("MISSING_BLOCK_HASH {number}"))
    }
}
impl StrictDb {
    fn apply(&mut self, changes: EvmState) -> Result<()> {
        for (address, account) in changes {
            if !account.is_touched() { continue; }
            self.touched.insert(address, true);
            if account.is_selfdestructed() || account.info.is_empty() {
                self.accounts.insert(address, None);
                self.storage_resets.insert(address,true);
                self.storage_writes.remove(&address);
                continue;
            }
            let created = account.is_created();
            let prior = self.accounts.remove(&address).context("commit for an unqueried unknown account")?;
            if created || prior.is_none() {
                self.storage_resets.insert(address,true);
                self.storage_writes.remove(&address);
            }
            let mut known = if created {
                KnownAccount { info: account.info.clone(), slots: BTreeMap::new(), complete_empty_base: true }
            } else {
                prior.unwrap_or(KnownAccount { info: account.info.clone(), slots: BTreeMap::new(), complete_empty_base: true })
            };
            known.info = account.info;
            if let Some(code) = &known.info.code {
                ensure!(code.hash_slow() == known.info.code_hash, "committed code hash mismatch");
                self.codes.insert(known.info.code_hash, code.clone());
            }
            for (slot, value) in account.storage {
                if value.is_changed() { self.storage_writes.entry(address).or_default().insert(slot,value.present_value()); }
                known.slots.insert(slot, value.present_value());
            }
            self.accounts.insert(address, Some(known));
        }
        Ok(())
    }
}

fn transaction_state_delta(changes: &EvmState, before: &StrictDb) -> Result<Value> {
    let mut rows = serde_json::Map::new();
    for (address,account) in changes {
        if !account.is_touched() { continue; }
        let prior = before.accounts.get(address).context("transaction delta for an unknown initial account")?;
        let exists = !account.is_selfdestructed() && !account.info.is_empty();
        let info = if exists { account.info.clone() } else { AccountInfo::default() };
        let writes: BTreeMap<String,String> = account.storage.iter().filter(|(_,slot)|exists && slot.is_changed())
            .map(|(key,slot)|(format!("0x{}",hex::encode(key.to_be_bytes::<32>())),format!("{:#x}",slot.present_value()))).collect();
        rows.insert(address_key(address),json!({"exists":exists,"nonce":format!("{:#x}",info.nonce),
            "balance":format!("{:#x}",info.balance),"code_hash":info.code_hash,
            "storage_reset":!exists || account.is_created() || prior.is_none(),"storage_changes":writes}));
    }
    Ok(Value::Object(rows))
}

#[derive(Default, Serialize)]
struct Trace {
    opcodes: BTreeMap<String, u64>,
    opcode_depths: BTreeMap<String, u64>,
    call_targets: BTreeMap<String, u64>,
    memory_alignments: BTreeMap<String, u64>,
    calls: Vec<Value>,
    calls_total: u64,
    max_depth: u64,
    max_memory_bytes: usize,
    memory_growth_steps: u64,
    expanded_memory_bytes: u64,
    steps_total: u64,
    steps: Vec<Value>,
    #[serde(skip)] step_limit: usize,
    #[serde(skip)] before: Option<(usize, u8, u64)>,
    #[serde(skip)] pending_step: Option<usize>,
    #[serde(skip)] frames: Vec<u64>,
    #[serde(skip)] next_frame: u64,
    #[serde(skip)] resource_advice: Option<resource_advice::ResourceAdvice>,
}
impl<DB: Database> Inspector<DB> for Trace {
    fn step(&mut self, i: &mut Interpreter, c: &mut EvmContext<DB>) {
        let op = i.current_opcode();
        let depth = c.journaled_state.depth();
        self.steps_total += 1;
        if let Some(advice)=&mut self.resource_advice {
            advice.step(i,&c.journaled_state,self.steps_total-1,self.frames.last().copied());
        }
        self.max_depth = self.max_depth.max(depth);
        *self.opcodes.entry(format!("0x{op:02x}")).or_default() += 1;
        *self.opcode_depths.entry(format!("{depth}:0x{op:02x}")).or_default() += 1;
        let offsets: &[usize] = match op {
            0x20 | 0x37 | 0x39 | 0x3e | 0x51 | 0x52 | 0x53 | 0xa0..=0xa4 | 0xf3 | 0xfd => &[0],
            0x3c | 0xf0 | 0xf5 => &[1], 0xf1 | 0xf2 => &[3, 5], 0xf4 | 0xfa => &[2, 4], _ => &[],
        };
        for &position in offsets {
            if let Some(v) = i.stack.data().iter().rev().nth(position) {
                let alignment = (*v & U256::from(31)).to::<u64>();
                *self.memory_alignments.entry(format!("0x{op:02x}:argument{position}:mod32={alignment}")).or_default() += 1;
            }
        }
        let memory = i.shared_memory.len();
        self.before = Some((memory, op, depth));
        self.pending_step = None;
        if self.steps.len() < self.step_limit {
            self.pending_step = Some(self.steps.len());
            self.steps.push(json!({"sequence":self.steps_total-1,"depth":depth,"pc":i.program_counter(),
                "host_frame_id":self.frames.last(),"storage_address":i.contract.target_address,"code_address":i.contract.bytecode_address,
                "caller":i.contract.caller,"call_value":format!("{:#x}",i.contract.call_value),"is_static":i.is_static,
                "opcode":format!("0x{op:02x}"),"gas_remaining_before":i.gas.remaining(),
                "memory_bytes_before":memory,"stack_height":i.stack.len(),
                "top17_stack":i.stack.data().iter().rev().take(17).map(|v|format!("{v:#x}")).collect::<Vec<_>>()}));
        }
    }
    fn step_end(&mut self, i: &mut Interpreter, c: &mut EvmContext<DB>) {
        if let Some(advice)=&mut self.resource_advice {
            advice.step_end(i,&c.journaled_state,self.frames.last().copied());
        }
        let after = i.shared_memory.len();
        self.max_memory_bytes = self.max_memory_bytes.max(after);
        if let Some((before, _, _)) = self.before.take() {
            if after > before { self.memory_growth_steps += 1; self.expanded_memory_bytes += (after-before) as u64; }
        }
        if let Some(index) = self.pending_step.take() {
            let step = &mut self.steps[index];
            step["gas_remaining_after_opcode"] = json!(i.gas.remaining());
            step["memory_bytes_after_opcode"] = json!(after);
            step["top17_stack_after_opcode"] = json!(i.stack.data().iter().rev().take(17).map(|v|format!("{v:#x}")).collect::<Vec<_>>());
            step["stack_height_after_opcode"] = json!(i.stack.len());
            step["instruction_result"] = json!(format!("{:?}",i.instruction_result));
            // CALL/CREATE opcodes can suspend: this is the immediate opcode
            // boundary, before the separately recorded child call completes.
        }
    }
    fn call(&mut self, c: &mut EvmContext<DB>, i: &mut CallInputs) -> Option<CallOutcome> {
        self.calls_total += 1;
        let frame = self.next_frame;
        self.next_frame += 1;
        let parent = self.frames.last().copied();
        if let Some(advice)=&mut self.resource_advice { advice.call(frame,parent,i,&c.journaled_state); }
        self.frames.push(frame);
        let target = i.bytecode_address;
        *self.call_targets.entry(address_key(&target)).or_default() += 1;
        let number = U256::from_be_slice(target.as_slice());
        let native = number>=U256::from(1) && number<=U256::from(9);
        if self.calls.len() < MAX_CALLS_RECORDED {
            self.calls.push(json!({"event":"call","sequence":self.calls_total-1,"depth":c.journaled_state.depth(),
                "host_frame_id":frame,"parent_host_frame_id":parent,
                "scheme":format!("{:?}",i.scheme),"code_address":target,"storage_address":i.target_address,
                "caller":i.caller,"is_static":i.is_static,"gas_limit":i.gas_limit,"input_bytes":i.input.len(),
                "native_input":(native && i.input.len()<=MAX_NATIVE_BYTES_RECORDED).then(||format!("0x{}",hex::encode(&i.input))),
                "native_input_truncated":native && i.input.len()>MAX_NATIVE_BYTES_RECORDED,
                "apparent_value":format!("{:#x}",i.call_value()),"transfer_value":i.transfer_value().map(|v|format!("{v:#x}")),
                "shanghai_precompile":native}));
        }
        None
    }
    fn call_end(&mut self, c: &mut EvmContext<DB>, inputs: &CallInputs, outcome: CallOutcome) -> CallOutcome {
        let frame = self.frames.pop();
        if let Some(advice)=&mut self.resource_advice { advice.call_end(frame,inputs,&outcome,&c.journaled_state); }
        let number = U256::from_be_slice(inputs.bytecode_address.as_slice());
        let native = number>=U256::from(1) && number<=U256::from(9);
        if self.calls.len() < MAX_CALLS_RECORDED {
            self.calls.push(json!({"event":"call_end","host_frame_id":frame,"result":format!("{:?}",outcome.result.result),
                "native_output":(native && outcome.result.output.len()<=MAX_NATIVE_BYTES_RECORDED).then(||format!("0x{}",hex::encode(&outcome.result.output))),
                "native_output_truncated":native && outcome.result.output.len()>MAX_NATIVE_BYTES_RECORDED,
                "gas_remaining":outcome.result.gas.remaining(),"refund_counter_before_cap":outcome.result.gas.refunded(),"output_bytes":outcome.result.output.len(),"output_keccak":keccak256(&outcome.result.output)}));
        }
        outcome
    }
    fn create(&mut self, c: &mut EvmContext<DB>, i: &mut CreateInputs) -> Option<CreateOutcome> {
        if let Some(advice)=&mut self.resource_advice { advice.forbidden_create(); }
        self.calls_total += 1;
        let frame = self.next_frame;
        self.next_frame += 1;
        let parent = self.frames.last().copied();
        self.frames.push(frame);
        if self.calls.len() < MAX_CALLS_RECORDED {
            self.calls.push(json!({"event":"create","depth":c.journaled_state.depth(),"caller":i.caller,
                "host_frame_id":frame,"parent_host_frame_id":parent,
                "scheme":format!("{:?}",i.scheme),"value":format!("{:#x}",i.value),"initcode_bytes":i.init_code.len(),"gas_limit":i.gas_limit}));
        }
        None
    }
    fn create_end(&mut self, _: &mut EvmContext<DB>, _: &CreateInputs, outcome: CreateOutcome) -> CreateOutcome {
        let frame = self.frames.pop();
        if self.calls.len() < MAX_CALLS_RECORDED {
            self.calls.push(json!({"event":"create_end","host_frame_id":frame,"address":outcome.address,
                "result":format!("{:?}",outcome.result.result),"gas_remaining":outcome.result.gas.remaining(),
                "refund_counter_before_cap":outcome.result.gas.refunded(),"output_bytes":outcome.result.output.len(),"output_keccak":keccak256(&outcome.result.output)}));
        }
        outcome
    }
}

fn load_db(bundle: &Value, facts: &AuthenticatedParent) -> Result<StrictDb> {
    ensure!(facts.schema_version == 1 && facts.bundle_sha256 == BUNDLE_SHA, "fact schema/bundle mismatch");
    ensure!(facts.account_storage_proofs_verified && facts.bytecode_hashes_verified, "input audit incomplete");
    ensure!(facts.audit_source_commit.len() == 40 && facts.audit_source_commit.bytes().all(|b|b.is_ascii_hexdigit()), "audit source pin missing");
    ensure!(facts.parent_state_root == hash(&bundle["parent_header"]["stateRoot"])?, "parent root mismatch");
    ensure!(facts.target_state_root == hash(&bundle["block"]["stateRoot"])?, "target root mismatch");
    let empty_root = B256::from_str(EMPTY_STORAGE)?;
    let mut codes = BTreeMap::new();
    for (key, value) in bundle["code_by_keccak256"].as_object().context("codes missing")? {
        let raw = Bytes::from(hex::decode(string(value)?.trim_start_matches("0x"))?);
        let key = B256::from_str(key)?;
        ensure!(keccak256(&raw) == key, "source bytecode hash mismatch");
        codes.insert(key, Bytecode::new_raw(raw));
    }
    ensure!(codes.contains_key(&keccak256([])), "explicit empty bytecode missing");
    let parent = bundle["parent_state_account_storage_proofs"].as_object().context("parent proofs missing")?;
    ensure!(parent.len() == 113 && parent.len() == facts.accounts.len(), "parent address coverage mismatch");
    let mut accounts = BTreeMap::new();
    for (address, proof) in parent {
        let address = Address::from_str(address)?;
        ensure!(address == addr(&proof["address"])?, "proof address mismatch");
        let f = facts.accounts.get(&address).context("authenticated account missing")?;
        let nonce: u64 = uint(&f.nonce)?.try_into()?;
        let balance = uint(&f.balance)?;
        ensure!(nonce == u64v(&proof["nonce"])? && balance == uint(string(&proof["balance"])?)?, "account numeric fact mismatch");
        ensure!(f.code_hash == hash(&proof["codeHash"])? && f.storage_root == hash(&proof["storageHash"])?, "account root fact mismatch");
        ensure!(f.storage_empty_authenticated == (f.storage_root == empty_root), "empty-storage fact mismatch");
        let mut slots = BTreeMap::new();
        for p in proof["storageProof"].as_array().context("storage proofs missing")? {
            let key = uint(string(&p["key"])?)?;
            let value = uint(string(&p["value"])?)?;
            let fact = f.storage.get(&B256::from(key.to_be_bytes::<32>())).context("authenticated slot missing")?;
            ensure!(uint(fact)? == value, "slot fact mismatch");
            ensure!(slots.insert(key,value).is_none(), "duplicate slot");
        }
        ensure!(slots.len() == f.storage.len(), "slot coverage mismatch");
        if !f.exists {
            ensure!(nonce == 0 && balance.is_zero() && f.code_hash == keccak256([]) && f.storage_root == empty_root, "noncanonical absent account");
            ensure!(slots.values().all(U256::is_zero), "absent account has storage");
            accounts.insert(address,None);
        } else {
            ensure!(codes.contains_key(&f.code_hash), "known account bytecode not supplied");
            accounts.insert(address,Some(KnownAccount { info: AccountInfo { balance, nonce, code_hash:f.code_hash, code:None },
                slots, complete_empty_base:f.storage_empty_authenticated }));
        }
    }
    let mut block_hashes = BTreeMap::new();
    block_hashes.insert(BLOCK-1,hash(&bundle["parent_header"]["hash"])?);
    Ok(StrictDb { accounts,codes,block_hashes,reads:BTreeMap::new(),touched:BTreeMap::new(),storage_writes:BTreeMap::new(),storage_resets:BTreeMap::new() })
}

fn decode_transactions(bundle: &Value) -> Result<Vec<TxEnvelope>> {
    let rows = bundle["transactions"].as_array().context("transactions missing")?;
    let block_rows = bundle["block"]["transactions"].as_array().context("block body missing")?;
    ensure!(rows.len()==30 && block_rows.len()==rows.len(), "transaction count mismatch");
    let mut txs = Vec::new();
    for (index,row) in rows.iter().enumerate() {
        ensure!(row["index"].as_u64()==Some(index as u64), "transaction order mismatch");
        let original = &row["original_transaction"];
        let raw = hex::decode(string(&row["signed_envelope"]["raw_signed_transaction"])?.trim_start_matches("0x"))?;
        let mut input = raw.as_slice();
        let tx = TxEnvelope::decode_2718(&mut input)?;
        ensure!(input.is_empty() && tx.encoded_2718()==raw, "noncanonical or trailing signed envelope");
        ensure!(matches!(tx,TxEnvelope::Legacy(_)|TxEnvelope::Eip2930(_)|TxEnvelope::Eip1559(_)), "non-Shanghai transaction type");
        ensure!(tx.chain_id()==Some(1), "unexpected/unprotected chain identifier");
        // Alloy's recovery normalizes high-s; EIP-2 requires rejecting it first.
        ensure!(tx.signature().normalize_s().is_none(), "noncanonical high-s signature at tx{index}");
        let sender = tx.recover_signer()?;
        ensure!(sender==addr(&original["from"])?, "recovered sender mismatch at tx{index}");
        ensure!(keccak256(&raw)==hash(&original["hash"])? && keccak256(&raw)==hash(&row["signed_envelope"]["transaction_hash"])?, "transaction hash mismatch");
        ensure!(original==&block_rows[index], "original transaction differs from ordered block body");
        txs.push(tx);
    }
    ensure!(proofs::calculate_transaction_root(&txs)==hash(&bundle["block"]["transactionsRoot"])?, "transaction trie root mismatch");
    Ok(txs)
}

fn replay(bundle: &Value, facts: &AuthenticatedParent, step_limit: usize, record_resources: bool, output: &Path) -> Result<Value> {
    ensure!(bundle["source_profile"].as_str()==Some("Ethereum mainnet historical Shanghai; not Osaka"), "fixture fork mismatch");
    let block = &bundle["block"];
    ensure!(u64v(&block["number"])?==BLOCK && u64v(&bundle["parent_header"]["number"])?==BLOCK-1, "block height mismatch");
    ensure!(hash(&block["parentHash"])?==hash(&bundle["parent_header"]["hash"])?, "parent link mismatch");
    ensure!(block["uncles"].as_array().context("uncles missing")?.is_empty(), "postmerge uncles supplied");
    let txs = decode_transactions(bundle)?;
    let mut db = load_db(bundle,facts)?;
    let mut receipts = Vec::new();
    let mut reports = Vec::new();
    let mut cumulative_gas = 0u64;
    let mut all_logs = Vec::new();
    let block_gas_limit = u64v(&block["gasLimit"])?;
    let env = BlockEnv { number:U256::from(BLOCK),coinbase:addr(&block["miner"])?,timestamp:uint(string(&block["timestamp"])?)?,
        gas_limit:U256::from(block_gas_limit),basefee:uint(string(&block["baseFeePerGas"])?)?,difficulty:uint(string(&block["difficulty"])?)?,
        prevrandao:Some(hash(&block["mixHash"])?),blob_excess_gas_and_price:None };
    for (index,tx) in txs.iter().enumerate() {
        ensure!(tx.gas_limit() <= block_gas_limit.checked_sub(cumulative_gas).context("block gas overflow")?, "transaction exceeds remaining block gas");
        let sender = tx.recover_signer()?;
        let txenv = TxEnv { caller:sender,gas_limit:tx.gas_limit(),gas_price:U256::from(tx.max_fee_per_gas()),
            transact_to:tx.kind(),value:tx.value(),data:tx.input().clone(),nonce:Some(tx.nonce()),chain_id:tx.chain_id(),
            access_list:tx.access_list().map(|x|x.0.clone()).unwrap_or_default(),
            gas_priority_fee:tx.max_priority_fee_per_gas().map(U256::from),..TxEnv::default() };
        let trace = Trace { step_limit,
            resource_advice:record_resources.then(||resource_advice::ResourceAdvice::new(&db)),..Trace::default() };
        let started = Instant::now();
        let (execution,mut trace) = {
            let mut evm = Evm::builder().with_db(&mut db).with_external_context(trace).with_spec_id(SpecId::SHANGHAI)
                .modify_cfg_env(|c|c.chain_id=1).modify_block_env(|b|*b=env.clone()).modify_tx_env(|t|*t=txenv)
                .append_handler_register(inspector_handle_register).build();
            let execution = evm.transact();
            (execution,std::mem::take(&mut evm.context.external))
        };
        let execution = match execution {
            Ok(execution) => execution,
            Err(error) => {
                let resource_error=trace.resource_advice.take().and_then(|advice|
                    advice.write(output,index,keccak256(tx.encoded_2718()),BUNDLE_SHA).err().map(|e|format!("{e:#}")));
                fs::write(output.join("failed-transaction.json"),serde_json::to_vec_pretty(&json!({
                    "index":index,"error":format!("{error:?}"),"partial_host_trace":trace,
                    "resource_capture_error":resource_error,
                    "scope":"partial reference execution ending at a strict error; not a completed workload"}))?)?;
                return Err(anyhow!("transaction {index}: {error:?}"));
            }
        };
        let host_execution_ms = started.elapsed().as_secs_f64()*1000.0;
        if let Some(advice)=trace.resource_advice.take() {
            // Recording errors fail the capture after unmodified Revm execution,
            // before committing this transaction to the strict host database.
            advice.write(output,index,keccak256(tx.encoded_2718()),BUNDLE_SHA)?;
        }
        let gas = execution.result.gas_used();
        cumulative_gas = cumulative_gas.checked_add(gas).context("cumulative gas overflow")?;
        let logs = execution.result.logs().to_vec();
        all_logs.extend(logs.clone());
        let receipt = Receipt { status:Eip658Value::Eip658(execution.result.is_success()),cumulative_gas_used:cumulative_gas,logs:logs.clone() }.with_bloom();
        let receipt = match tx { TxEnvelope::Legacy(_)=>ReceiptEnvelope::Legacy(receipt),TxEnvelope::Eip2930(_)=>ReceiptEnvelope::Eip2930(receipt),TxEnvelope::Eip1559(_)=>ReceiptEnvelope::Eip1559(receipt),_=>unreachable!() };
        let refund = match &execution.result {ExecutionResult::Success{gas_refunded,..}=>*gas_refunded,_=>0};
        let state_delta = transaction_state_delta(&execution.state,&db)?;
        fs::write(output.join(format!("state-delta-{index:02}.json")),serde_json::to_vec_pretty(&json!({
            "schema_version":1,"bundle_sha256":BUNDLE_SHA,"transaction_index":index,
            "transaction_hash":keccak256(tx.encoded_2718()),"accounts":state_delta,
            "scope":"committed full transaction delta, including nonce, prepayment, execution and fee/refund accounting; before block withdrawals"}))?)?;
        reports.push(json!({"index":index,"hash":keccak256(tx.encoded_2718()),"recovered_sender":sender,"nonce":tx.nonce(),
            "gas_limit":tx.gas_limit(),"max_fee_per_gas":tx.max_fee_per_gas().to_string(),"max_priority_fee_per_gas":tx.max_priority_fee_per_gas().map(|v|v.to_string()),
            "success":execution.result.is_success(),"halt":execution.result.is_halt(),"charged_gas":gas,"cumulative_charged_gas":cumulative_gas,
            "refund_gas":refund,"unused_limit_minus_charged_gas":tx.gas_limit()-gas,
            "gross_gas_before_refund":gas.checked_add(refund).context("gross gas overflow")?,
            "output":execution.result.output().map(|b|format!("0x{}",hex::encode(b))),"logs":logs,
            "receipt_2718":format!("0x{}",hex::encode(receipt.encoded_2718())),"host_execution_ms":host_execution_ms,
            "trace":trace}));
        fs::write(output.join(format!("transaction-{index:02}.json")),serde_json::to_vec_pretty(reports.last().unwrap())?)?;
        db.apply(execution.state)?;
        receipts.push(receipt);
    }
    ensure!(cumulative_gas==EXPECTED_GAS && cumulative_gas==u64v(&block["gasUsed"])?, "executed block gas mismatch");
    let receipt_root = proofs::calculate_receipt_root(&receipts);
    ensure!(receipt_root==hash(&block["receiptsRoot"])?, "receipt trie root mismatch");
    let bloom = Receipt {status:Eip658Value::Eip658(true),cumulative_gas_used:cumulative_gas,logs:all_logs}.bloom_slow();
    ensure!(bloom==Bloom::from_str(string(&block["logsBloom"])?)?, "block logs bloom mismatch");
    let mut withdrawals = Vec::new();
    for w in block["withdrawals"].as_array().context("withdrawals missing")? {
        withdrawals.push(Withdrawal {index:u64v(&w["index"])?,validator_index:u64v(&w["validatorIndex"])?,address:addr(&w["address"])?,amount:u64v(&w["amount"])?});
    }
    ensure!(withdrawals.len()==16, "withdrawal count mismatch");
    let withdrawal_root = proofs::calculate_withdrawals_root(&withdrawals);
    ensure!(withdrawal_root==hash(&block["withdrawalsRoot"])?, "withdrawal trie root mismatch");
    for w in &withdrawals {
        let account = db.accounts.get_mut(&w.address).context("withdrawal recipient missing from authenticated parent")?;
        if account.is_none() {
            *account=Some(KnownAccount {info:AccountInfo::default(),slots:BTreeMap::new(),complete_empty_base:true});
            db.storage_resets.insert(w.address,true);
        }
        let account = account.as_mut().unwrap();
        account.info.balance = account.info.balance.checked_add(w.amount_wei()).context("withdrawal balance overflow")?;
        db.touched.insert(w.address,true);
    }
    let mut final_changes = serde_json::Map::new();
    for address in db.touched.keys() {
        let account = db.accounts.get(address).context("touched final account missing")?;
        let info = account.as_ref().map(|a|a.info.clone()).unwrap_or_default();
        let writes: BTreeMap<String,String> = db.storage_writes.get(address).into_iter().flatten()
            .map(|(key,value)|(format!("0x{}",hex::encode(key.to_be_bytes::<32>())),format!("{value:#x}"))).collect();
        final_changes.insert(address_key(address),json!({"exists":account.is_some(),"nonce":format!("{:#x}",info.nonce),
            "balance":format!("{:#x}",info.balance),"code_hash":info.code_hash,
            "storage_reset":db.storage_resets.get(address).copied().unwrap_or(false),"storage_changes":writes}));
    }
    fs::write(output.join("final-account-changes.json"),serde_json::to_vec_pretty(&json!({"schema_version":1,"bundle_sha256":BUNDLE_SHA,
        "parent_state_root":facts.parent_state_root,"target_state_root":facts.target_state_root,"accounts":final_changes}))?)?;
    // Compare the actual final values to supplied poststate facts. Full partial-trie
    // reconstruction/root authentication is independently audited, not claimed here.
    let post = bundle["expected_post_state_account_storage_proofs"].as_object().context("poststate proofs missing")?;
    let mut checked_slots = 0;
    for (text,p) in post {
        let address = Address::from_str(text)?;
        let info = db.basic(address).map_err(|e|anyhow!(e))?.unwrap_or_default();
        ensure!(info.balance==uint(string(&p["balance"])?)? && info.nonce==u64v(&p["nonce"])? && info.code_hash==hash(&p["codeHash"])?, "final account mismatch {address}");
        for slot in p["storageProof"].as_array().context("post slots missing")? {
            let key = uint(string(&slot["key"])?)?;
            ensure!(db.storage(address,key).map_err(|e|anyhow!(e))?==uint(string(&slot["value"])?)?, "final storage mismatch {address} {key:#x}");
            checked_slots += 1;
        }
    }
    ensure!(db.touched.keys().all(|a|post.contains_key(&address_key(a))), "touched account absent from expected poststate");
    Ok(json!({"schema_version":1,"scope":"offline reference execution; no circuit witness, IOP or full-block proof", "fork":"Shanghai","block_number":BLOCK,
        "transactions":reports,"transactions_executed":receipts.len(),"aggregate_charged_gas":cumulative_gas,"receipts_root":receipt_root,
        "transaction_root":proofs::calculate_transaction_root(&txs),"logs_bloom":bloom,"withdrawals_root":withdrawal_root,"withdrawals_applied":withdrawals.len(),
        "final_supplied_account_values_checked":post.len(),"final_supplied_storage_values_checked":checked_slots,"final_touched_accounts":db.touched.len(),
        "final_state_root_recomputed":false,"target_state_root_claim":facts.target_state_root,"database_reads":db.reads,
        "parent_proof_authentication":"required separate deterministic input-audit sidecar; this binary does not verify MPT paths",
        "limitations":["Header/hash/MPT authentication is a separate input-audit gate", "Supplied final account/slot comparisons are not full updated-trie root reconstruction", "Host opcode counts are not circuit component visits", "No RPC fallback", "Step records and call event arrays are bounded; aggregate opcode/target counts are untruncated"]}))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let resource_advice=args.last().is_some_and(|s|s=="--resource-advice");
    let positional=&args[..args.len()-usize::from(resource_advice)];
    ensure!((4..=5).contains(&positional.len()),"usage: rsp-offline-replay BUNDLE_JSON AUTHENTICATED_PARENT_JSON FRESH_OUTPUT_DIR [STEP_LIMIT_PER_TX<=100000] [--resource-advice]");
    let output = PathBuf::from(&args[3]);
    ensure!(!output.exists(),"output directory already exists");
    let step_limit = positional.get(4).map(|s|s.parse()).transpose()?.unwrap_or(0);
    ensure!(step_limit<=MAX_STEPS_RECORDED,"step trace bound exceeded");
    let (bytes,bundle) = read_json(&PathBuf::from(&args[1]))?;
    ensure!(sha(&bytes)==BUNDLE_SHA,"pinned bundle SHA256 mismatch");
    let (fact_bytes,fact_value) = read_json(&PathBuf::from(&args[2]))?;
    let facts: AuthenticatedParent = serde_json::from_value(fact_value)?;
    fs::create_dir(&output)?;
    let started = Instant::now();
    let outcome = replay(&bundle,&facts,step_limit,resource_advice,&output);
    let mut report = match outcome {Ok(v)=>v,Err(e)=>json!({"status":"failed","error":format!("{e:#}"),"scope":"offline reference replay; no proof"})};
    report["bundle_sha256"] = json!(sha(&bytes));
    report["authenticated_parent_sha256"] = json!(sha(&fact_bytes));
    report["audit_source_commit"] = json!(facts.audit_source_commit);
    report["wall_ms"] = json!(started.elapsed().as_secs_f64()*1000.0);
    fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;
    println!("{}",json!({"output":output,"status":report.get("status").cloned().unwrap_or(json!("passed")),"wall_ms":report["wall_ms"]}));
    if report.get("status")==Some(&json!("failed")) { bail!("offline replay failed; see report.json"); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_state_and_history_fail_closed() {
        let mut db = StrictDb { accounts:BTreeMap::new(),codes:BTreeMap::new(),block_hashes:BTreeMap::new(),reads:BTreeMap::new(),touched:BTreeMap::new(),storage_writes:BTreeMap::new(),storage_resets:BTreeMap::new() };
        let address = Address::ZERO;
        assert!(db.basic(address).unwrap_err().starts_with("MISSING_ACCOUNT"));
        assert!(db.storage(address,U256::ZERO).unwrap_err().starts_with("MISSING_STORAGE_ACCOUNT"));
        assert!(db.code_by_hash(B256::ZERO).unwrap_err().starts_with("MISSING_CODE"));
        assert!(db.block_hash(BLOCK-2).unwrap_err().starts_with("MISSING_BLOCK_HASH"));
    }
    #[test]
    fn only_known_empty_or_absent_storage_can_supply_unlisted_zero() {
        let address = Address::ZERO;
        let mut db = StrictDb { accounts:BTreeMap::new(),codes:BTreeMap::new(),block_hashes:BTreeMap::new(),reads:BTreeMap::new(),touched:BTreeMap::new(),storage_writes:BTreeMap::new(),storage_resets:BTreeMap::new() };
        db.accounts.insert(address,Some(KnownAccount {info:AccountInfo::default(),slots:BTreeMap::from([(U256::ZERO,U256::from(7))]),complete_empty_base:false}));
        assert_eq!(db.storage(address,U256::ZERO).unwrap(),U256::from(7));
        assert!(db.storage(address,U256::from(1)).unwrap_err().starts_with("MISSING_SLOT"));
        db.accounts.get_mut(&address).unwrap().as_mut().unwrap().complete_empty_base=true;
        assert_eq!(db.storage(address,U256::from(1)).unwrap(),U256::ZERO);
        db.accounts.insert(address,None);
        assert!(db.basic(address).unwrap().is_none());
        assert_eq!(db.storage(address,U256::from(1)).unwrap(),U256::ZERO);
    }
}
