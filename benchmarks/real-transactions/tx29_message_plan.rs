//! Actual block 18,884,864 / tx29 empty-code transfer witness recipe.
//! Conditional on externally authenticated P29/Q29 roots and account-node data.
//! This drives existing kernels/coordinators; it is not an EVM interpreter.
use rcs::{Error, ErrorPath, ErrorType, Result};
use rcs::dsl::Program;
use rcs::programs::evm::{admitted_message, declarations, message_plan, message_witness,
    root_auxiliary, root_public, trie_accounts, validate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, path::PathBuf};

const BLOCK: u64 = 18_884_864;
const RUN: u64 = BLOCK * 64 + 29;
const CLOCK: u64 = 10;
const FRAME: u64 = 1;
const INPUT_OWNER: u64 = (1 << 48) + 29;
const FINAL_CLOCK: u64 = 1_000_000;
const TX_HASH: &str = "0x47c3f96f6b7485c3d95c997c55d705f176c1d2564fad36fa9e094348df571b02";
const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
const SOURCE_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const CALLER: [u64; 3] = [13_970_677_754_229_403_621, 15_956_949_102_304_770_204, 2_502_042_256];
const TARGET: [u64; 3] = [4_442_463_761_353_200_708, 3_748_493_853_119_996_023, 2_858_704_610];
const EMPTY_HASH: [u64; 4] = [0x7bfad8045d85a470, 0xe500b653ca82273b,
    0x927e7db2dcc703c0, 0xc5d2460186f7233c];
type Frames = Vec<Vec<Vec<u64>>>;

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, detail.into())
}
fn require(ok: bool, detail: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(detail)) }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AccountState {
    exists: bool,
    nonce: u64,
    balance: [u64; 4],
    storage_root: [u64; 4],
    code_hash: [u64; 4],
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AccountPair {
    address: [u64; 3],
    before: AccountState,
    after: AccountState,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Node {
    digest: [u64; 4],
    bytes: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema_version: u32,
    bundle_sha256: String,
    transaction_hash: String,
    scope: String,
    admission: admitted_message::AdmittedMessage,
    old_root: [u64; 4],
    new_root: [u64; 4],
    accounts: Vec<AccountPair>,
    nodes: Vec<Node>,
    expected: root_public::PublicClaims,
}

fn subtract(a: [u64; 4], b: [u64; 4]) -> Result<[u64; 4]> {
    let mut out = [0; 4]; let mut borrow = false;
    for i in 0..4 {
        let (v, b0) = a[i].overflowing_sub(b[i]);
        let (v, b1) = v.overflowing_sub(u64::from(borrow));
        out[i] = v; borrow = b0 || b1;
    }
    require(!borrow, "tx29 transfer balance underflow")?; Ok(out)
}
fn add(a: [u64; 4], b: [u64; 4]) -> Result<[u64; 4]> {
    let mut out = [0; 4]; let mut carry = false;
    for i in 0..4 {
        let (v, c0) = a[i].overflowing_add(b[i]);
        let (v, c1) = v.overflowing_add(u64::from(carry));
        out[i] = v; carry = c0 || c1;
    }
    require(!carry, "tx29 transfer balance overflow")?; Ok(out)
}
fn check(input: &Input) -> Result<(&AccountPair, &AccountPair)> {
    let a = &input.admission;
    require(input.schema_version == 1 && input.transaction_hash == TX_HASH
        && input.bundle_sha256 == BUNDLE_SHA && !input.scope.is_empty(), "tx29 input identity")?;
    require(matches!(a.kind, admitted_message::MessageKind::Call)
        && a.run == RUN && a.generation == RUN && a.initial_clock == CLOCK,
        "tx29 admitted namespace/kind")?;
    require(a.environment.block_number == [BLOCK, 0, 0, 0]
        && a.environment.chain_id == [1, 0, 0, 0]
        && a.environment.gas_price == [54_387_353_197, 0, 0, 0]
        && a.environment.coinbase == a.caller
        && a.environment.blob_base_fee == [0; 4] && a.environment.blob_hashes.is_empty(),
        "tx29 Shanghai environment")?;
    require(a.caller == CALLER && a.target == TARGET && a.value == [0x91f823c94fbfb9d, 0, 0, 0]
        && a.gas == 11_000 && a.input.owner == INPUT_OWNER && a.input.offset == 0
        && a.input.bytes.is_empty(), "tx29 actual transfer/input/gas")?;
    let mut expected_warm = BTreeSet::from([a.caller, a.target, a.environment.coinbase]);
    expected_warm.extend((1..=9).map(|i| [i, 0, 0]));
    require(a.warm_slots.is_empty() && a.warm_accounts.len() == expected_warm.len()
        && a.warm_accounts.iter().copied().collect::<BTreeSet<_>>() == expected_warm,
        "tx29 exact Shanghai initial warmth")?;
    admitted_message::normalize(a)?;
    require(input.expected.summary.status == 0 && input.expected.summary.unused_gas == 11_000
        && input.expected.summary.refund_bits == 0 && input.expected.summary.output_size == 0
        && input.expected.summary.output_hash == EMPTY_HASH
        && input.expected.summary.log_count == 0 && input.expected.events.is_empty(),
        "tx29 actual successful empty output summary")?;
    require(input.accounts.len() == 2, "tx29 requires exactly two account paths")?;
    let caller = input.accounts.iter().find(|p| p.address == a.caller)
        .ok_or_else(|| invalid("tx29 caller proof missing"))?;
    let target = input.accounts.iter().find(|p| p.address == a.target)
        .ok_or_else(|| invalid("tx29 target proof missing"))?;
    for p in [caller, target] {
        require(p.before.exists && p.after.exists && p.before.code_hash == EMPTY_HASH
            && p.after.code_hash == EMPTY_HASH && p.before.nonce == p.after.nonce
            && p.before.storage_root == p.after.storage_root,
            "tx29 P29/Q29 existing empty-code account invariants")?;
    }
    require(caller.after.balance == subtract(caller.before.balance, a.value)?
        && target.after.balance == add(target.before.balance, a.value)?,
        "tx29 P29/Q29 value transition")?;
    Ok((caller, target))
}

fn history_admission_controls(admission: &admitted_message::AdmittedMessage) -> Result<()> {
    let mut public = serde_json::to_value(admission)?;
    public["environment"]["block_hashes"] = json!([]);
    let absent: admitted_message::AdmittedMessage = serde_json::from_value(public.clone())?;
    require(admitted_message::normalize(&absent)?.auxiliary.iter()
        .all(|t| !(t[1] == 3 && t[2] == 18)), "omitted BLOCKHASH acquired a public value")?;
    // A supplied hash is data from the authenticated outer context, not a
    // value inferred by this adapter. The negative cases never become claims.
    for number in [BLOCK, BLOCK - 257] {
        public["environment"]["block_hashes"] = json!([{"number":[number,0,0,0],"hash":[0,0,0,0]}]);
        let malformed = serde_json::from_value(public.clone())?;
        require(admitted_message::normalize(&malformed).is_err(), "out-of-window BLOCKHASH admitted")?;
    }
    public["environment"]["block_hashes"] = json!([
        {"number":[BLOCK-1,0,0,0],"hash":[0,0,0,0]},
        {"number":[BLOCK-1,0,0,0],"hash":[0,0,0,0]}]);
    let malformed = serde_json::from_value(public)?;
    require(admitted_message::normalize(&malformed).is_err(), "duplicate BLOCKHASH admitted")?;
    Ok(())
}

/// Literal packet multiset from generated component frames. It is used only
/// to discover their resource endpoints; final acceptance uses the ordinary
/// complete message validator, not this bookkeeping.
struct Builder<'a> {
    program: &'a Program,
    names: &'a [String],
    steps: Vec<Value>,
    balance: BTreeMap<Vec<u64>, i64>,
    /// Set only from the actual root_message_begin pending packet.
    frame: u64,
}
impl Builder<'_> {
    fn record(&mut self, operation: Value, frames: &Frames) -> Result<validate::WordMessages> {
        validate::local_frames(&self.program.source, frames)?;
        let messages = validate::word_messages(&self.program.source, frames)?;
        for (rows, delta) in [(&messages.sends, 1), (&messages.receives, -1)] {
            for t in rows { *self.balance.entry(t.clone()).or_default() += delta; }
        }
        self.steps.push(json!({"replacement_key":null,"operation":operation}));
        Ok(messages)
    }
    fn kernel(&mut self, name: &str, inputs: Vec<u64>) -> Result<validate::WordMessages> {
        let id = self.names.iter().position(|n| n == name)
            .ok_or_else(|| invalid(format!("missing tx29 source kernel {name}")))?;
        let execution = self.program.run(id as u32, &inputs, |_, site, context, count| {
            rcs::programs::evm::integers::witness_advice(site, context, count)
        })?;
        self.record(json!({"kind":"kernel","component":name,"inputs":inputs}), &execution.frames)
    }
    fn one(messages: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
        let selected = messages.iter().filter(|t| t.first() == Some(&tag)).collect::<Vec<_>>();
        require(selected.len() == 1, "tx29 generated packet tag is not unique")?;
        Ok(selected[0].clone())
    }
    fn positive(&self, predicate: impl Fn(&[u64]) -> bool) -> Result<Vec<Vec<u64>>> {
        let mut out = vec![];
        for (t, &count) in &self.balance {
            if count > 0 && predicate(t) {
                require(count == 1, "tx29 resource endpoint duplicated")?; out.push(t.clone());
            }
        }
        Ok(out)
    }
    fn field(&self, owner: [u64; 3], key: u64) -> Result<Vec<u64>> {
        let rows = self.positive(|t| t.len() == 15 && t[0..2] == [1, 16]
            && t[2..5] == owner && t[5] == RUN && t[6..10] == [key, 0, 0, 0])?;
        require(rows.len() == 1, "tx29 generated account field is not unique")?;
        Ok(rows[0].clone())
    }
    fn scratch(&mut self) -> Result<()> {
        let demands = self.positive(|t| t.len() == 6 && t[0] == 5)?;
        for d in demands {
            require(d[2] == RUN && ((d[3] == self.frame && matches!(d[1], 0 | 3 | 4))
                || (d[1] == 21 && d[3] == RUN)), "unexpected tx29 scratch demand")?;
            let rows = self.positive(|t| t.len() == 9 && t[0] == 1 && t[1] == d[1] && t[2] == d[3])?;
            let words = rows.iter().map(|t| json!({"index":t[3],"timestamp":t[4],"value":&t[5..9]})).collect::<Vec<_>>();
            let job = json!({"run":RUN,"namespace":d[1],"owner":d[3],"limit":d[4],"final_clock":d[5],"words":words});
            let execution = declarations::execute(self.program, self.names, &serde_json::from_value(job.clone())?)?;
            self.record(json!({"kind":"scratch_declarations","job":job}), &execution.frames)?;
        }
        Ok(())
    }
    fn journal(&mut self) -> Result<()> {
        let demand = self.positive(|t| t.len() == 4 && t[0] == 24)?;
        require(demand.len() == 1 && demand[0][1] == RUN, "tx29 journal demand")?;
        let d = &demand[0];
        let headers = self.positive(|t| t.len() == 9 && t[0..3] == [1, 8, RUN])?;
        require(headers.len() == 2, "tx29 existing-target transfer must append two journal records")?;
        let mut args = vec![RUN, 0, d[2], d[3]];
        for (i, h) in headers.iter().enumerate() {
            require(h[3] == i as u64, "tx29 journal keys must be the generated prefix")?;
            args.extend([h[3], h[4]]);
            for namespace in 8..=10 {
                let rows = self.positive(|t| t.len() == 9 && t[0..3] == [1, namespace, RUN] && t[3] == h[3])?;
                require(rows.len() == 1 && rows[0][4] == h[4], "tx29 journal triple stamps")?;
                args.extend(&rows[0][5..9]);
            }
        }
        self.kernel("declare_journal_2", args)?;
        self.kernel("declare_journal_anchor", vec![RUN, 2, d[2], d[3]])?;
        Ok(())
    }
}

fn build_with_allocator(program: &Program, names: &[String], input: Input,
    initial_allocator: &[u64]) -> Result<Value> {
    require(initial_allocator.len() == 2 && initial_allocator[0] == 27
        && initial_allocator[1] > 0 && initial_allocator[1] < (1u64 << 32),
        "tx29 requires the actual bounded incoming global allocator")?;
    let (caller, target) = check(&input)?;
    history_admission_controls(&input.admission)?;
    let caller = caller.clone(); let target = target.clone();
    let a = &input.admission;
    let normalized = admitted_message::normalize(a)?;
    let mut b = Builder { program, names, steps: vec![], balance: BTreeMap::new(), frame: 0 };
    let mut args = normalized.authorization[1..].to_vec();
    args.extend([initial_allocator[1], 1 << 20, 1024, FINAL_CLOCK, 2, FINAL_CLOCK, 0, 0]);
    let sent = b.kernel("root_message_begin", args)?;
    let pending = Builder::one(&sent.sends, 91)?;
    require(Builder::one(&sent.receives, 27)?.as_slice() == initial_allocator,
        "tx29 root did not consume the supplied actual allocator")?;
    require(pending.len() == 28 && pending[4] == initial_allocator[1],
        "tx29 root frame is not the actual allocated pending frame")?;
    b.frame = pending[4];
    let allocated = Builder::one(&sent.sends, 27)?;
    require(allocated.len() == 2 && b.frame.checked_add(1) == Some(allocated[1]),
        "tx29 actual root allocation did not advance exactly once")?;
    let catalogue = Builder::one(&sent.sends, 94)?;
    let mut args = pending[1..].to_vec(); args.push(catalogue[4]);
    let sent = b.kernel("root_catalogue_finish", args)?;
    let mut args = Builder::one(&sent.sends, 91)?[1..].to_vec();
    let target_metadata = [target.before.nonce, 0, 0, 1];
    args.extend(target_metadata); args.extend(target.before.balance);
    args.extend([0; 4]); // Canonical inactive code-property input; no property read.
    args.extend([0; 4]); // Initial metadata/balance/property/warm timestamps.
    let sent = b.kernel("root_call_resolve", args)?;
    let pending = Builder::one(&sent.sends, 91)?;
    require(pending.len() == 28 && pending[1] == 2 && pending[24..28] == [0; 4],
        "tx29 resolver did not select ordinary empty code")?;
    let metadata = b.field(a.target, 2)?;
    let head = b.positive(|t| t.len() == 4 && t[0..2] == [21, RUN])?;
    require(head.len() == 1 && head[0][3] == 0, "tx29 fresh journal head")?;
    let mut args = pending[1..].to_vec(); args.extend(caller.before.balance);
    args.extend(target.before.balance); args.extend(target_metadata);
    args.extend([0, 0, metadata[10], head[0][2]]);
    let sent = b.kernel("root_call_value_distinct", args)?;
    let sent = b.kernel("root_frame_call", Builder::one(&sent.sends, 91)?[1..].to_vec())?;
    let sent = b.kernel("root_launch_empty", Builder::one(&sent.sends, 91)?[1..].to_vec())?;
    let sent = b.kernel("root_halt_adapter", Builder::one(&sent.sends, 16)?[1..].to_vec())?;
    let mut args = Builder::one(&sent.sends, 71)?[1..].to_vec();
    let head = b.positive(|t| t.len() == 4 && t[0..2] == [21, RUN])?;
    require(head.len() == 1 && head[0][3] == 2, "tx29 final journal head")?;
    args.extend([0, 0, head[0][3], head[0][2]]);
    let sent = b.kernel("root_settle_success", args)?;
    let settled = Builder::one(&sent.sends, 88)?;
    let public_job = json!({"settled":{"run":settled[1],"frame":settled[2],"clock":settled[3],
        "status":settled[4],"unused_gas":settled[5],"output_namespace":settled[6],
        "output_owner":settled[7],"output_offset":settled[8],"output_size":settled[9],"refund_bits":settled[10]},
        "log_count":{"timestamp":0,"count":0},"metadata":[],"memory":[],"expected":input.expected});
    let execution = root_public::execute(program, names, serde_json::from_value(public_job.clone())?)?;
    b.record(json!({"kind":"root_public","job":public_job}), &execution.frames)?;

    let mut accounts = vec![];
    for p in [&caller, &target] {
        let balance = b.field(p.address, 0)?;
        require(balance[11..15] == p.after.balance, "generated tx29 account balance differs from Q29")?;
        let mut fields = json!({"balance":{"timestamp":balance[10],"value":&balance[11..15]}});
        if p.address == a.target {
            let metadata = b.field(p.address, 2)?;
            require(metadata[11..15] == [p.after.nonce, 0, 0, 1], "generated tx29 account metadata differs from Q29")?;
            fields["metadata"] = json!({"timestamp":metadata[10],"value":&metadata[11..15]});
        }
        accounts.push(json!({"address":p.address,"fields":fields,
            "lifecycle":[{"timestamp":0,"value":0},{"timestamp":0,"value":0},{"timestamp":0,"value":0},{"timestamp":0,"value":0}],
            "initial_code":if p.address == a.target {json!({"handle":0,"size":0})} else {Value::Null},"slots":[]}));
    }
    let allocator = b.positive(|t| t.len() == 2 && t[0] == 27)?;
    require(allocator.len() == 1, "tx29 trie must consume the actual unique allocated frontier")?;
    let trie_job = json!({"run":RUN,"scope_owner":[0,0,0],"generation":RUN,"next_owner":allocator[0][1],
        "old_root":input.old_root,"new_root":input.new_root,"nodes":input.nodes,"accounts":accounts,"manifests":[]});
    let execution = trie_accounts::execute(program, names, serde_json::from_value(trie_job.clone())?)?;
    let work = execution.report.work.clone();
    require(execution.report.allocator_after.len() == 2 && execution.report.allocator_after[0] == 27,
        "tx29 trie allocator report shape")?;
    let reported_final_allocator = execution.report.allocator_after.clone();
    let final_next_owner = reported_final_allocator[1];
    require(final_next_owner < INPUT_OWNER, "tx29 allocated owner overlaps reserved immutable input")?;
    b.record(json!({"kind":"trie_accounts","job":trie_job}), &execution.frames)?;
    let mut args = vec![RUN, RUN]; args.extend(input.old_root); args.extend(input.new_root); args.extend(&work[12..21]);
    b.kernel("root_state_selected", args)?;

    let warm = b.positive(|t| t.len() == 15 && t[0..2] == [1, 14] && t[5] == RUN)?;
    let state = warm.iter().map(|t| json!({"namespace":14,"owner":&t[2..5],"key":&t[6..10],"timestamp":t[10],"value":&t[11..15]})).collect::<Vec<_>>();
    let auxiliary_job = json!({"admission":a,"state":state,"input_timestamps":[],"history_timestamps":[],"environment_timestamps":vec![0u64;11]});
    let execution = root_auxiliary::execute(program, names, serde_json::from_value(auxiliary_job.clone())?)?;
    b.record(json!({"kind":"root_auxiliary","job":auxiliary_job}), &execution.frames)?;
    b.scratch()?; b.journal()?;
    let final_allocators = b.positive(|t| t.len() == 2 && t[0] == 27)?;
    require(final_allocators == vec![reported_final_allocator],
        "tx29 final allocator is not the actual generated frontier")?;
    let negative_allocators = b.balance.iter().filter(|(row, count)| **count < 0
        && row.len() == 2 && row[0] == 27).collect::<Vec<_>>();
    require(negative_allocators.len() == 1 && negative_allocators[0].0.as_slice() == initial_allocator
        && *negative_allocators[0].1 == -1,
        "tx29 recipe has a different or repeated incoming allocator")?;
    let plan = json!({"claim":{"admission":a,"old_root":input.old_root,"new_root":input.new_root,
        "initial_next_owner":initial_allocator[1],"final_next_owner":final_next_owner,"expected":input.expected},"steps":b.steps});
    // The full recipe is replayed by MessagePlan, including all coordinators;
    // no bookkeeping endpoint is accepted as an external boundary packet.
    Ok(plan)
}

/// Same actual source-kernel recipe as the checked standalone tx29 path.
/// Only an incoming public allocator endpoint is supplied; all physical frames
/// and downstream owners are regenerated, never globally relabelled.
pub fn indexed_plan(program: &Program, names: &[String], input: Value,
    actual_initial_allocator: &[u64]) -> Result<Value> {
    build_with_allocator(program, names, serde_json::from_value(input)?, actual_initial_allocator)
}

fn build(program: &Program, names: &[String], input: Input) -> Result<Value> {
    build_with_allocator(program, names, input, &[27, FRAME])
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4); parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 3 { return Err("SOURCE_JSON TX29_INPUT_JSON FRESH_OUTPUT_DIR".into()); }
    let out = PathBuf::from(&args[2]); if out.exists() { return Err("fresh output required".into()); }
    let source = std::fs::read(&args[0])?;
    if format!("{:x}", Sha256::digest(&source)) != SOURCE_SHA { return Err("tx29 original source hash mismatch".into()); }
    let (program, names) = rcs::programs::evm::circuit::compile(&String::from_utf8(source)?, 0)?;
    let input_bytes = std::fs::read(&args[1])?;
    let provenance: Value = serde_json::from_slice(&input_bytes)?;
    let input: Input = serde_json::from_slice(&input_bytes)?;
    let plan = build(&program, &names, input)?;
    let execution = message_plan::execute(&program, &names, serde_json::from_value(plan.clone())?)?;
    for (name, frames) in names.iter().zip(&execution.witness.frames) {
        require(frames.is_empty() || !(name.starts_with("opcode_")
            || name.starts_with("root_create_") || name == "root_launch_native"
            || name == "root_call_resolve_delegate" || name.contains("SELFDESTRUCT")),
            "tx29 left the reviewed ordinary empty-code source subset")?;
    }
    let roundtrip: message_witness::MessageWitness = serde_json::from_value(serde_json::to_value(&execution.witness)?)?;
    message_witness::validate(&program, &names, &roundtrip.claim, &roundtrip.frames)?;
    std::fs::create_dir_all(&out)?;
    std::fs::write(out.join("message-plan.json"), serde_json::to_vec_pretty(&plan)?)?;
    std::fs::write(out.join("message-witness.json"), serde_json::to_vec(&execution.witness)?)?;
    std::fs::write(out.join("validation.json"), serde_json::to_vec_pretty(&execution.report)?)?;
    std::fs::write(out.join("input-provenance.json"), serde_json::to_vec_pretty(&json!({
        "bundle_sha256":provenance["bundle_sha256"],"input_scope":provenance["scope"],
        "input_sha256":format!("{:x}",Sha256::digest(&input_bytes)),"source_sha256":SOURCE_SHA,
        "arithmetic_scope":"P29/Q29 account balances checked; preparation and fees are separately authenticated",
        "no_new_proof":true,"history_admission_controls":4}))?)?;
    println!("{}", json!({"completed":true,"no_new_proof":true,"scope":"actualtx29 admitted-message conditional on authenticated P29/Q29, not full block proof","output":out}));
    Ok(())
}
