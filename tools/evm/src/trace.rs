//! Observational hooks only: never overwrite a call/result/interpreter value.
use crate::{db::StrictDb, phase::PhasePool, resource_advice::ResourceAdvice};
use alloy_evm::eth::EthEvmContext;
use alloy_primitives::{keccak256, Bytes, B256};
use anyhow::{ensure, Context, Result};
use revm::{context_interface::{ContextTr, LocalContextTr}, Inspector,
    interpreter::{CallInput, CallInputs, CallOutcome, CreateInputs, CreateOutcome,
        Interpreter, InterpreterAction, interpreter_types::Jumps},
    precompile::{PrecompileSpecId, Precompiles}};
use serde_json::{json, Value};
use std::path::Path;
use std::collections::BTreeMap;
const MAX_STEPS: usize = 500_000;
const MAX_CALLS: usize = 200_000;

pub fn instruction_result(i: &Interpreter) -> String {
    match &i.bytecode.action {
        None => "Continue".into(),
        Some(InterpreterAction::NewFrame(_)) => "CallOrCreate".into(),
        Some(InterpreterAction::Return(result)) => format!("{:?}", result.result),
    }
}
fn journal_stage(c:&EthEvmContext<&mut StrictDb>, stage:&str)->Value {
    let j=&c.journaled_state;
    let accounts=j.state.iter().map(|(address,a)|{
        let slots=a.storage.iter().map(|(slot,s)|(format!("0x{slot:064x}"),json!({
            "raw_original":s.original_value,"current":s.present_value,"slot_transaction_id":s.transaction_id,
            "transaction_original":if s.transaction_id==j.transaction_id{s.original_value}else{s.present_value},
            "cold":s.is_cold_transaction_id(j.transaction_id),"raw_cold":s.is_cold}))).collect::<BTreeMap<_,_>>();
        (format!("{address:#x}"),json!({"nonce":a.info.nonce,"balance":a.info.balance,"code_hash":a.info.code_hash,
            "loaded_code_bytes":a.info.code.as_ref().map(|code|code.original_bytes()),
            "delegation_target":a.info.code.as_ref().and_then(|code|code.eip7702_address()),
            "status_bits":a.status.bits(),"account_transaction_id":a.transaction_id,
            "cold":a.is_cold_transaction_id(j.transaction_id),"touched":a.is_touched(),
            "created":a.is_created(),"selfdestructed":a.is_selfdestructed(),
            "loaded_as_not_existing":a.is_loaded_as_not_existing(),"empty":a.is_empty(),"storage":slots}))
    }).collect::<BTreeMap<_,_>>();
    let mut precompiles=j.warm_addresses.precompiles().iter().copied().collect::<Vec<_>>();precompiles.sort();
    let access=j.warm_addresses.access_list().iter().map(|(address,keys)|{
        let mut keys=keys.iter().copied().collect::<Vec<_>>();keys.sort();(format!("{address:#x}"),keys)
    }).collect::<BTreeMap<_,_>>();
    let transient=j.transient_storage.iter().map(|((address,key),value)|
        ((format!("{address:#x}"),format!("{key:#x}")),format!("{value:#x}")))
        .collect::<BTreeMap<_,_>>().into_iter().map(|((address,key),current)|
            json!({"address":address,"key":key,"current":current})).collect::<Vec<_>>();
    json!({"stage":stage,"journal_transaction_id":j.transaction_id,"journal_depth":j.depth,
        "journal_entries":j.journal.len(),"accounts":accounts,"logs":j.logs,
        "preloaded_precompile_addresses":precompiles,"preloaded_coinbase":j.warm_addresses.coinbase(),
        "preloaded_access_list":access,"transient_storage":transient,
        "transient_absent_value":"0x0","journal_commit_projection":crate::execution::delta(&j.state),
        "standalone_authenticated_state_root":false,"rcs_authority":false})
}
#[derive(Default)]
pub struct Trace {
    enabled: bool, total: u64, next_frame: u64, frames: Vec<u64>,
    steps: Vec<Value>, calls: Vec<Value>, pending: Option<usize>,
    frontiers: Vec<Value>, error: Option<String>, advice: Option<ResourceAdvice>,
    root_refund: Option<i64>, root_unused: Option<u64>, call_bytes: usize,
    // Compact root facts remain available when debug call/byte budgets fill.
    root_call_start:Option<Value>, root_call_end:Option<Value>,
    root_stages:Vec<Value>,
    phase_pool:Option<PhasePool>, phase_error:Option<String>,
    phase_before:bool, phase_after:bool, root_creation:bool,
}
impl Trace {
    pub(crate) fn with_phase_pool(pool:PhasePool)->Self {
        Self {phase_pool:Some(pool),..Self::default()}
    }
    pub(crate) fn take_phase_pool(&mut self)->Result<PhasePool> {
        self.phase_pool.take().context("missing canonical phase node pool")
    }
    pub fn begin(&mut self, advice: ResourceAdvice) {
        let phase_pool=self.phase_pool.take();
        *self = Self {enabled:true,advice:Some(advice),phase_pool,..Self::default()};
    }
    fn record_root_phase(&mut self,c:&EthEvmContext<&mut StrictDb>,stage:&str,before:bool) {
        let mut value=journal_stage(c,stage);
        value["message_state_role"]=json!(if before{"before_value_transfer"}else{"after_message_before_fees"});
        let result=(||->Result<Value>{
            ensure!(!(if before{self.phase_before}else{self.phase_after}),"duplicate root phase");
            self.phase_pool.as_mut().context("missing canonical phase node pool")?
                .observe(c.db(),&c.journaled_state.state)
        })();
        match result {
            Ok(authenticated)=>{
                value["authenticated_state"]=authenticated;
                value["standalone_authenticated_state_root"]=json!(true);
                if before{self.phase_before=true;}else{self.phase_after=true;}
            }
            Err(error)=>{self.phase_error.get_or_insert_with(||format!("{error:#}"));
                value["phase_error"]=json!(format!("{error:#}"));}
        }
        self.root_stages.push(value);
    }
    fn record_call(&mut self, value: Value) {
        if self.calls.len() < MAX_CALLS { self.calls.push(value); }
        else { self.error.get_or_insert_with(||"call trace cap reached; partial trace".into()); }
    }
    pub fn finish(&mut self, path:&Path,index:usize,hash:B256,input_sha256:&str) -> Result<Value> {
        self.enabled=false;
        ensure!(self.phase_error.is_none(),"authenticated phase capture failed: {:?}",self.phase_error);
        let complete=self.error.is_none() && self.frames.is_empty() && self.steps.len() as u64==self.total;
        let resource_complete=if let Some(a)=self.advice.take(){a.write(path,index,hash,input_sha256)?}else{false};
        let report=json!({"schema_version":1,"transaction_index":index,"transaction_hash":hash,
            "scope":"internal WG advice, not RCS proof authority","trace_complete":complete,
            "resource_capture_complete":resource_complete,"error":self.error,"steps_total":self.total,
            "steps":self.steps,"calls":self.calls,"known_unsupported_frontiers":self.frontiers,
            "raw_refund_before_cap":self.root_refund,"unused_execution_gas":self.root_unused,
            "root_call_start":self.root_call_start,"root_call_end":self.root_call_end,
            "root_stages":self.root_stages,
            "root_phase_state_complete":self.phase_before&&self.phase_after,
            "root_creation":self.root_creation,
            "saved_rcs_witness_complete":false});
        Ok(report)
    }
}
impl<'db> Inspector<EthEvmContext<&'db mut StrictDb>> for Trace {
    fn initialize_interp(&mut self,_:&mut Interpreter,c:&mut EthEvmContext<&'db mut StrictDb>){
        if self.enabled&&self.frames.len()==1{
            self.root_stages.push(journal_stage(c,"after_root_frame_initialization_before_first_opcode"));
        }
    }
    fn step(&mut self,i:&mut Interpreter,c:&mut EthEvmContext<&'db mut StrictDb>) {
        if !self.enabled{return;}
        let sequence=self.total;self.total+=1;let op=i.bytecode.opcode();
        if let Some(a)=&mut self.advice {a.step(i,&c.journaled_state,sequence,self.frames.last().copied());}
        if matches!(op,0xf0|0xf5|0xff|0x49|0x4a) {
            self.frontiers.push(json!({"sequence":sequence,"opcode":format!("0x{op:02x}"),
                "reason":"current original-RCS frontend coverage requires explicit review"}));
        }
        self.pending=None;
        if self.steps.len()<MAX_STEPS {
            self.pending=Some(self.steps.len());
            self.steps.push(json!({"sequence":sequence,"host_frame_id":self.frames.last(),
                "depth":c.journaled_state.depth,"pc":i.bytecode.pc(),"opcode":format!("0x{op:02x}"),
                "storage_address":i.input.target_address,"code_address":i.input.bytecode_address,
                "caller":i.input.caller_address,"call_value":format!("{:#x}",i.input.call_value),
                "is_static":i.runtime_flag.is_static,"gas_remaining_before":i.gas.remaining(),
                "memory_bytes_before":i.memory.len(),"stack_height":i.stack.len(),
                "top17_stack":i.stack.data().iter().rev().take(17).map(|v|format!("{v:#x}")).collect::<Vec<_>>()}));
        } else {self.error.get_or_insert_with(||"opcode trace cap reached; partial trace".into());}
    }
    fn step_end(&mut self,i:&mut Interpreter,c:&mut EthEvmContext<&'db mut StrictDb>) {
        if !self.enabled{return;}
        if let Some(a)=&mut self.advice {a.step_end(i,&c.journaled_state,self.frames.last().copied());}
        if let Some(index)=self.pending.take(){
            let row=&mut self.steps[index];row["gas_remaining_after_opcode"]=json!(i.gas.remaining());
            row["memory_bytes_after_opcode"]=json!(i.memory.len());row["instruction_result"]=json!(instruction_result(i));
            row["stack_height_after_opcode"]=json!(i.stack.len());
            row["top17_stack_after_opcode"]=json!(i.stack.data().iter().rev().take(17).map(|v|format!("{v:#x}")).collect::<Vec<_>>());
        }
    }
    fn call(&mut self,c:&mut EthEvmContext<&'db mut StrictDb>,i:&mut CallInputs)->Option<CallOutcome>{
        if !self.enabled{return None;}
        let frame=self.next_frame;self.next_frame+=1;let parent=self.frames.last().copied();
        let native=Precompiles::new(PrecompileSpecId::from_spec_id(c.cfg.spec)).contains(&i.bytecode_address);
        if parent.is_none(){
            self.record_root_phase(c,
                "after_pre_execution_and_initial_target_load_before_root_frame_checkpoint_and_value_transfer",true);
            let (input_bytes,input_hash)=match &i.input {
                CallInput::Bytes(bytes)=>(bytes.len(),Some(keccak256(bytes))),
                CallInput::SharedBuffer(range) if range.is_empty()=>(0,Some(keccak256([]))),
                CallInput::SharedBuffer(range)=>(range.len(),c.local.shared_memory_buffer_slice(range.clone())
                    .map(|bytes|keccak256(&*bytes))),
            };
            self.root_call_start=Some(json!({"schema_version":1,"event":"call","host_frame_id":frame,
                "parent_host_frame_id":parent,"code_address":i.bytecode_address,
                "storage_address":i.target_address,"caller":i.caller,
                "scheme":format!("{:?}",i.scheme),"is_static":i.is_static,"gas_limit":i.gas_limit,
                "input_bytes":input_bytes,"input_hash":input_hash,"native":native,
                "apparent_value":format!("{:#x}",i.call_value()),
                "transfer_value":i.transfer_value().map(|v|format!("{v:#x}"))}));
        }
        let input=(||->Result<Bytes>{match &i.input{
            CallInput::Bytes(bytes)=>{ensure!(bytes.len()<=1<<20,"call input exceeds capture cap");Ok(bytes.clone())},
            CallInput::SharedBuffer(range)=>{
                // Revm uses usize::MAX..usize::MAX for empty calldata;
                // that exact empty range does not require a live buffer slice.
                if range.start==range.end{return Ok(Bytes::new());}
                ensure!(range.len()<=1<<20,"call input exceeds capture cap");
                let data=c.local.shared_memory_buffer_slice(range.clone()).context("call input shared buffer unavailable")?;
                ensure!(data.len()==range.len(),"call input length mismatch");Ok(Bytes::copy_from_slice(&data))
            }
        }})();
        match input {
            Ok(input)=>{
                self.call_bytes=self.call_bytes.saturating_add(input.len());
                if self.call_bytes>64<<20{self.error.get_or_insert_with(||"call byte capture budget reached".into());}
                if let Some(a)=&mut self.advice{a.call(frame,parent,i,input.clone(),&c.journaled_state);}
                self.record_call(json!({"event":"call","host_frame_id":frame,"parent_host_frame_id":parent,
                    "code_address":i.bytecode_address,"storage_address":i.target_address,"caller":i.caller,
                    "known_executed_code_hash":i.known_bytecode.0,
                    "known_executed_code_bytes":i.known_bytecode.1.original_bytes(),
                    "designation_target_at_code_address":c.journaled_state.state.get(&i.bytecode_address)
                        .and_then(|a|a.info.code.as_ref()).and_then(|code|code.eip7702_address()),
                    "scheme":format!("{:?}",i.scheme),"is_static":i.is_static,"gas_limit":i.gas_limit,
                    "input_bytes":input.len(),"input":(self.call_bytes<=64<<20).then_some(input),"native":native,"apparent_value":format!("{:#x}",i.call_value()),
                    "transfer_value":i.transfer_value().map(|v|format!("{v:#x}")),"refund_before_cap_pending":true}));
            }
            Err(error)=>{self.error.get_or_insert_with(||format!("{error:#}"));}
        }
        if native { self.frontiers.push(json!({"host_frame_id":frame,"native":i.bytecode_address,
            "reason":"native receipt/frontend adapter required; bytes are advice only"})); }
        self.frames.push(frame);None
    }
    fn call_end(&mut self,c:&mut EthEvmContext<&'db mut StrictDb>,i:&CallInputs,outcome:&mut CallOutcome){
        if !self.enabled{return;}
        let frame=self.frames.pop();
        if !outcome.result.result.is_ok(){self.frontiers.push(json!({"host_frame_id":frame,
            "result":format!("{:?}",outcome.result.result),"reason":"non-success frontend path requires explicit RCS coverage"}));}
        if let Some(a)=&mut self.advice{a.call_end(frame,i,outcome,&c.journaled_state);}
        if self.frames.is_empty(){self.root_refund=Some(outcome.result.gas.refunded());self.root_unused=Some(outcome.result.gas.remaining());
            self.record_root_phase(c,"after_root_frame_commit_or_revert_before_last_frame_and_transaction_post_execution",false);
            self.root_call_end=Some(json!({"schema_version":1,"event":"call_end","host_frame_id":frame,
                "result":format!("{:?}",outcome.result.result),"gas_remaining":outcome.result.gas.remaining(),
                "refund_counter_before_cap":outcome.result.gas.refunded(),
                "output_bytes":outcome.result.output.len(),"output_hash":keccak256(&outcome.result.output)}));
        }
        self.call_bytes=self.call_bytes.saturating_add(outcome.result.output.len());
        let within_cap=outcome.result.output.len()<=1<<20&&self.call_bytes<=64<<20;
        if !within_cap{self.error.get_or_insert_with(||"call output exceeds capture cap".into());}
        self.record_call(json!({"event":"call_end","host_frame_id":frame,"result":format!("{:?}",outcome.result.result),
            "gas_remaining":outcome.result.gas.remaining(),"refund_counter_before_cap":outcome.result.gas.refunded(),
            "output":within_cap.then_some(&outcome.result.output),"output_bytes":outcome.result.output.len(),
            "output_capture_complete":within_cap}));
    }
    fn create(&mut self,c:&mut EthEvmContext<&'db mut StrictDb>,i:&mut CreateInputs)->Option<CreateOutcome>{
        if !self.enabled{return None;}
        let frame=self.next_frame;self.next_frame+=1;let parent=self.frames.last().copied();self.frames.push(frame);
        if parent.is_none(){self.root_creation=true;
            self.record_root_phase(c,"after_pre_execution_before_root_create_nonce_checkpoint_and_value_transfer",true);}
        if let Some(a)=&mut self.advice{a.forbidden_create();}
        self.frontiers.push(json!({"host_frame_id":frame,"reason":"CREATE frontend adapter not implemented"}));
        let within_cap=i.init_code().len()<=1<<20;
        if !within_cap{self.error.get_or_insert_with(||"CREATE init code capture cap".into());}
        self.record_call(json!({"event":"create","host_frame_id":frame,"parent_host_frame_id":parent,
            "caller":i.caller(),"scheme":format!("{:?}",i.scheme()),"gas_limit":i.gas_limit(),
            "value":i.value(),"init_code":within_cap.then_some(i.init_code()),"init_code_bytes":i.init_code().len(),
            "capture_complete":within_cap}));None
    }
    fn create_end(&mut self,c:&mut EthEvmContext<&'db mut StrictDb>,_:&CreateInputs,outcome:&mut CreateOutcome){
        if !self.enabled{return;}let frame=self.frames.pop();
        if self.frames.is_empty(){
            self.record_root_phase(c,"after_root_create_commit_or_revert_before_last_frame_and_transaction_post_execution",false);}
        self.record_call(json!({"event":"create_end","host_frame_id":frame,"address":outcome.address,
            "result":format!("{:?}",outcome.result.result),"gas_remaining":outcome.result.gas.remaining(),
            "output_bytes":outcome.result.output.len(),"output_hash":alloy_primitives::keccak256(&outcome.result.output)}));
    }
}
