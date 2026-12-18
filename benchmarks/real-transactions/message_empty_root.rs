//! Complete existing empty-root message recipe with a real incoming allocator.
//! Only the pinned tx29 existing-account value-transfer domain is supported.
//! No opcode/STOP/lease/owner rewriting or new circuit semantics.
#[path = "tx29_message_plan.rs"]
mod checked_empty_recipe;
#[path = "message_claim.rs"]
mod indexed_claim;

use rcs::{Error, ErrorPath, ErrorType, Result};
use rcs::dsl::Program;
use rcs::programs::evm::{admitted_message::AdmittedMessage, ecrecover, message_plan,
    message_witness::{MessageWitness, MessageWitnessReport}};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const INDEX: usize = 29;
const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
const TX_HASH: &str = "0x47c3f96f6b7485c3d95c997c55d705f176c1d2564fad36fa9e094348df571b02";

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(condition: bool, reason: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(invalid(reason)) }
}
fn hexadecimal(value: &Value) -> Result<Vec<u8>> {
    let text = value.as_str().ok_or_else(|| invalid("required hex bytes missing"))?;
    let raw = text.strip_prefix("0x").ok_or_else(|| invalid("missing hex prefix"))?;
    require(raw.is_ascii() && raw.len()%2 == 0, "hex byte syntax")?;
    (0..raw.len()).step_by(2).map(|index| u8::from_str_radix(&raw[index..index+2],16)
        .map_err(|_| invalid("invalid hex byte"))).collect()
}
fn limbs(value: &Value, exact_root: bool) -> Result<[u64;4]> {
    let text = value.as_str().ok_or_else(|| invalid("required hex word missing"))?;
    let raw = text.strip_prefix("0x").ok_or_else(|| invalid("missing word prefix"))?;
    require(raw.is_ascii() && !raw.is_empty() && raw.len() <= 64 && (!exact_root || raw.len() == 64),
        "word/root width")?;
    let mut out = [0;4];
    for (index, word) in out.iter_mut().enumerate() {
        let end = raw.len().saturating_sub(16*index);
        if end != 0 {
            *word = u64::from_str_radix(&raw[end.saturating_sub(16)..end],16)
                .map_err(|_| invalid("invalid word limb"))?;
        }
    }
    Ok(out)
}
fn account(value: &Value) -> Result<Value> {
    let nonce = limbs(&value["nonce"],false)?;
    require(nonce[1..] == [0;3], "account nonce exceeds u64")?;
    let exists = value["exists"].as_bool().ok_or_else(|| invalid("explicit account existence missing"))?;
    Ok(json!({"exists":exists,"nonce":nonce[0],"balance":limbs(&value["balance"],false)?,
        "storage_root":limbs(&value["storage_root"],true)?,"code_hash":limbs(&value["code_hash"],true)?}))
}
fn address_text(address: [u64;3]) -> Result<String> {
    require(address[2] <= u64::from(u32::MAX), "account address exceeds160 bits")?;
    Ok(format!("0x{:08x}{:016x}{:016x}",address[2],address[1],address[0]))
}

pub struct EmptyRoot {
    pub plan: Value,
    pub witness: MessageWitness,
    pub validation: MessageWitnessReport,
    pub initial_allocator: Vec<u64>,
    pub final_allocator: Vec<u64>,
    pub metadata: Value,
}

/// Caller pins the actual guarded source/worker and all selected indexed files.
/// Provider fields are candidates: the genuine trie/source jobs below close
/// them under the typed P/Q roots. The incoming27 is the preceding global
/// frontier, never a reset or a fabricated private resource endpoint.
pub fn execute(program: &Program, names: &[String], boundaries: &Value,
    checked_data: &Value, transaction_index: usize, actual_incoming27: &[u64]) -> Result<EmptyRoot> {
    require(names.len() == 898 && program.source.components.len() == 898
        && names[897] == ecrecover::SUCCESS_COMPONENT
        && names.iter().collect::<BTreeSet<_>>().len() == names.len(),
        "empty root requires actual unique appended-worker898 source")?;
    require(transaction_index == INDEX && checked_data["schema_version"] == 2
        && checked_data["transaction_index"] == INDEX && checked_data["bundle_sha256"] == BUNDLE_SHA
        && checked_data["transaction_hash"] == TX_HASH,
        "bounded actual indexed empty-root identity")?;
    require(actual_incoming27.len() == 2 && actual_incoming27[0] == 27
        && actual_incoming27[1] > 0 && actual_incoming27[1] < (1u64 << 32),
        "actual incoming allocator shape/domain")?;
    let expected = indexed_claim::public_claims(boundaries, INDEX)?;
    let phase = &boundaries["transactions"][INDEX];
    require(phase["transaction_hash"] == TX_HASH
        && checked_data["roots"]["before_transaction"] == phase["before_root"]
        && checked_data["roots"]["prepared_message"] == phase["prepared_root"]
        && checked_data["roots"]["message_result"] == phase["message_root"]
        && checked_data["roots"]["settled_transaction"] == phase["settled_root"],
        "indexed provider phase roots differ")?;
    let candidate = &phase["candidate_message"];
    let admission: AdmittedMessage = serde_json::from_value(candidate["admission"].clone())?;
    let old_root: [u64;4] = serde_json::from_value(candidate["old_root"].clone())?;
    let new_root: [u64;4] = serde_json::from_value(candidate["new_root"].clone())?;
    require(old_root == limbs(&checked_data["roots"]["prepared_message"],true)?
        && new_root == limbs(&checked_data["roots"]["message_result"],true)?,
        "indexed empty-root P/Q byte/limb mismatch")?;
    let mut accounts = vec![];
    for address in [admission.caller, admission.target] {
        let text = address_text(address)?;
        let image = &checked_data["accounts"][text.as_str()];
        accounts.push(json!({"address":address,"before":account(&image["before"])? ,
            "after":account(&image["after"])?}));
    }
    let directory = checked_data["nodes"].as_object().ok_or_else(|| invalid("actual trie-node directory missing"))?;
    require(!directory.is_empty() && directory.len() <= 4096, "bounded empty-root trie nodes")?;
    let mut nodes = vec![];
    for (digest, node) in directory {
        let bytes = hexadecimal(&node["rlp"])?;
        require(!bytes.is_empty() && bytes.len() <= 4096 && node["bytes"].as_u64() == Some(bytes.len() as u64),
            "actual trie-node byte dimensions")?;
        nodes.push(json!({"digest":limbs(&json!(digest),true)?,"bytes":bytes}));
    }
    let input = json!({"schema_version":1,"bundle_sha256":BUNDLE_SHA,"transaction_hash":TX_HASH,
        "scope":"Indexed P29/Q29 raw account/node candidates; genuine source jobs bind all endpoints",
        "admission":admission,"old_root":old_root,"new_root":new_root,
        "accounts":accounts,"nodes":nodes,"expected":expected});
    let plan = checked_empty_recipe::indexed_plan(program,names,input,actual_incoming27)?;
    let execution = message_plan::execute(program,names,serde_json::from_value(plan.clone())?)?;
    require(serde_json::to_value(&execution.witness.claim)? == plan["claim"], "empty-root recipe/actual claim mismatch")?;
    let initial = execution.report.initial_boundary.iter().filter(|row| row.len()==2 && row[0]==27).cloned().collect::<Vec<_>>();
    let final_rows = execution.report.final_boundary.iter().filter(|row| row.len()==2 && row[0]==27).cloned().collect::<Vec<_>>();
    require(initial == vec![actual_incoming27.to_vec()] && final_rows.len()==1
        && final_rows[0][1] > actual_incoming27[1], "actual complete empty-root allocator boundary")?;
    let actual_admission = serde_json::from_value(serde_json::to_value(&execution.witness.claim.admission)?)?;
    let independent = indexed_claim::assemble(boundaries,INDEX,actual_admission,actual_incoming27,&final_rows[0],vec![])?;
    require(serde_json::to_value(independent)? == serde_json::to_value(&execution.witness.claim)?
        && execution.report.pending_native_checks==0 && execution.witness.frames[897].is_empty(),
        "empty-root complete claim differs from selected independent phase")?;
    for (name, frames) in names.iter().zip(&execution.witness.frames) {
        require(frames.is_empty() || !(name.starts_with("opcode_") || name.starts_with("root_create_")
            || name=="root_launch_native" || name=="root_call_resolve_delegate" || name.contains("SELFDESTRUCT")),
            "empty-root recipe entered an unsupported execution family")?;
    }
    let metadata = json!({"scope":"Complete actualtx29 admitted-message recipe; no enclosing transaction/block validation",
        "transaction_index":INDEX,"transaction_hash":TX_HASH,"host_opcodes":0,
        "initial_allocator":actual_incoming27,"final_allocator":final_rows[0],
        "root_frame":actual_incoming27[1],"source_components":898,"actual_source_recipe":true,
        "global_owner_relabeling":false,"fabricated_stop_or_child_lease":false,
        "full_message_validation":true,"pending_native_checks":0});
    Ok(EmptyRoot {plan,witness:execution.witness,validation:execution.report,
        initial_allocator:actual_incoming27.to_vec(),final_allocator:final_rows[0].clone(),metadata})
}
