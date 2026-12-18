//! Generate the real tx0 nonempty-code root prelude with existing components.
//! This is an OPEN witness fragment, not a MessageClaim or execution proof.
//! Account roots/values are candidate input data until the trie closes them.
//! Scanner/manifest/environment promises use replacement keys: a completed
//! message must regenerate their final timestamps, not add private endpoints.
use rcs::{Error, ErrorPath, ErrorType, Result};
use rcs::dsl::Program;
use rcs::programs::evm::{admitted_message, control::ExecutionControl, copy::MemoryWord, hash_slices, integers, validate};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Frames = Vec<Vec<Vec<u64>>>;
pub const BLOCK: u64 = 18_884_864;
pub const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
pub const FRAME: u64 = 1;
const CALLER: &str = "0xe75ed6f453c602bd696ce27af11565edc9b46b0d";
const TARGET: &str = "0x00000000009e50a7ddb7a7b0e2ee6604fd120e49";

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, message.into())
}
fn require(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(invalid(message)) }
}
fn text(value: &Value) -> Result<&str> {
    value.as_str().ok_or_else(|| invalid("required tx0 string is missing"))
}
fn hexadecimal(value: &Value) -> Result<Vec<u8>> {
    let value = text(value)?.strip_prefix("0x").ok_or_else(|| invalid("missing hex prefix"))?;
    require(value.len() % 2 == 0, "odd-length byte encoding")?;
    (0..value.len()).step_by(2).map(|index|
        u8::from_str_radix(&value[index..index + 2], 16).map_err(|_| invalid("invalid hex byte"))).collect()
}
fn number(value: &Value) -> Result<u64> {
    let raw = text(value)?.strip_prefix("0x").ok_or_else(|| invalid("missing quantity prefix"))?;
    u64::from_str_radix(raw, 16).map_err(|_| invalid("quantity exceeds u64"))
}
fn limbs(value: &Value) -> Result<[u64; 4]> {
    let raw = text(value)?.strip_prefix("0x").ok_or_else(|| invalid("missing word prefix"))?;
    require(raw.len() <= 64, "word exceeds 256 bits")?;
    let mut words = [0; 4];
    for (index, word) in words.iter_mut().enumerate() {
        let end = raw.len().saturating_sub(16 * index);
        if end == 0 { break; }
        let start = end.saturating_sub(16);
        *word = u64::from_str_radix(&raw[start..end], 16).map_err(|_| invalid("invalid word limb"))?;
    }
    Ok(words)
}
fn byte_word(bytes: &[u8]) -> [u64; 4] {
    let mut padded = [0; 32]; padded[..bytes.len()].copy_from_slice(bytes);
    std::array::from_fn(|index| u64::from_be_bytes(padded[24 - 8 * index..32 - 8 * index].try_into().unwrap()))
}
fn unique(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let selected: Vec<_> = rows.iter().filter(|row| row.first() == Some(&tag)).collect();
    require(selected.len() == 1, "generated prelude packet tag is not unique")?;
    Ok(selected[0].clone())
}

/// Actual nonempty code bytes proposed for one owned catalogue job. Formatting
/// does not authenticate this object: the scanner/hash components check digest.
pub struct CodeImage {
    pub digest: [u64; 4],
    pub bytes: Vec<u8>,
}
impl CodeImage {
    pub fn from_hex(digest: &str, bytes: &str) -> Result<Self> {
        require(digest.len() == 66, "code digest must encode exactly 32 bytes")?;
        let image = Self {digest:limbs(&json!(digest))?,bytes:hexadecimal(&json!(bytes))?};
        require(!image.bytes.is_empty(), "empty code has no nonempty catalogue job")?;
        Ok(image)
    }
}

pub struct RootPrelude {
    pub admission: admitted_message::AdmittedMessage,
    pub frames: Frames,
    pub steps: Vec<Value>,
    pub control: Vec<u64>,
    /// Literal generated packet balance, sends minus receives. Nonzero entries
    /// are open obligations; they are never a complete-message public boundary.
    pub balance: BTreeMap<Vec<u64>, i64>,
    /// Last generated RAM word per namespace/owner/index, for subsequent advice.
    pub memory: BTreeMap<(u64, u64, u64), Vec<u64>>,
    pub code_handle: u64,
    /// Handles are allocated by actual loader components, never by input data.
    pub code_handles: BTreeMap<[u64; 4], u64>,
    pub next_owner: u64,
}
struct Builder<'a> {
    program: &'a Program,
    names: &'a [String],
    prelude: RootPrelude,
}
impl Builder<'_> {
    fn record(&mut self, operation: Value, replacement_key: Option<String>, frames: Frames,
        declares_memory: bool) -> Result<validate::WordMessages> {
        validate::local_frames(&self.program.source, &frames)?;
        let messages = validate::word_messages(&self.program.source, &frames)?;
        for (rows, delta) in [(&messages.sends, 1), (&messages.receives, -1)] {
            for row in rows { *self.prelude.balance.entry(row.clone()).or_default() += delta; }
        }
        let mut receives = BTreeMap::<Vec<u64>, usize>::new();
        for row in &messages.receives {
            if row.len() == 9 && row[0] == 1 { *receives.entry(row.clone()).or_default() += 1; }
        }
        for row in &messages.sends {
            if row.len() == 9 && row[0] == 1 {
                let cancels = receives.get_mut(row).is_some_and(|count| {
                    if *count == 0 { false } else { *count -= 1; true }
                });
                // Equal read/write packets have no history effect. Only the
                // explicit owned declaration producers below may seed such a
                // provisional zero-clock history. An inactive partial tail
                // must never replace the scanner's actual last code word.
                if cancels && (!declares_memory || self.prelude.memory
                    .get(&(row[1], row[2], row[3])).is_some_and(|old| old != row)) { continue; }
                // Packet enumeration is by physical component, not execution
                // order. Strict resource clocks select the final history.
                let key = (row[1], row[2], row[3]);
                if let Some(old) = self.prelude.memory.get(&key) {
                    require(old[4] != row[4] || old[5..9] == row[5..9],
                        "generated RAM histories disagree at the same clock")?;
                    if old[4] > row[4] { continue; }
                }
                self.prelude.memory.insert(key, row.clone());
            }
            if row.len() == 2 && row[0] == 27 { self.prelude.next_owner = row[1]; }
        }
        for (destination, mut produced) in self.prelude.frames.iter_mut().zip(frames) { destination.append(&mut produced); }
        self.prelude.steps.push(json!({"replacement_key":replacement_key,"operation":operation}));
        Ok(messages)
    }
    fn kernel(&mut self, component: &str, inputs: Vec<u64>, replacement_key: Option<String>) -> Result<validate::WordMessages> {
        let id = self.names.iter().position(|name| name == component)
            .ok_or_else(|| invalid(format!("missing root-prelude component {component}")))?;
        let execution = self.program.run(id as u32, &inputs, |_, site, context, count|
            integers::witness_advice(site, context, count))?;
        let declares_memory = matches!(component, "code_scan_direct_first" | "code_scan_direct_rest"
            | "code_scan_done" | "code_load_hash_complete" | "root_environment_declare");
        self.record(json!({"kind":"kernel","component":component,"inputs":inputs}), replacement_key, execution.frames, declares_memory)
    }
    fn account_endpoint(&self, owner: &[u64; 3], key: u64) -> Result<Vec<u64>> {
        let rows: Vec<_> = self.prelude.balance.iter().filter(|(row, count)|
            **count > 0 && row.len() == 15 && row[..2] == [1, 16] && row[2..5] == *owner
                && row[5] == self.prelude.admission.generation && row[6..10] == [key, 0, 0, 0]).collect();
        require(rows.len() == 1 && *rows[0].1 == 1, "account endpoint is not uniquely generated")?;
        Ok(rows[0].0.clone())
    }
    fn load_code(&mut self, request: Vec<u64>, code: &[u8], digest: [u64; 4]) -> Result<Vec<u64>> {
        let handle = self.prelude.next_owner;
        require(self.prelude.code_handles.insert(digest, handle).is_none(),
            "duplicate owned code catalogue digest")?;
        let mut inputs = request[1..].to_vec(); inputs.push(handle);
        let messages = self.kernel("code_load_direct", inputs, None)?;
        let mut cursor = unique(&messages.sends, 37)?;
        while cursor[7] != 0 {
            let index = usize::try_from(cursor[6]).map_err(|_| invalid("code index exceeds usize"))?;
            let start = index.checked_mul(32).ok_or_else(|| invalid("code index overflow"))?;
            require(start < code.len(), "scanner cursor exceeds actual code")?;
            let mut inputs = cursor[1..9].to_vec();
            inputs.extend(byte_word(&code[start..code.len().min(start + 32)]));
            inputs.extend([0; 4]);
            let name = if index == 0 { "code_scan_direct_first" } else { "code_scan_direct_rest" };
            let messages = self.kernel(name, inputs, Some(format!("tx0:code-scan:{handle}:{index}")))?;
            cursor = unique(&messages.sends, 37)?;
        }
        let mut inputs = cursor[1..].to_vec(); inputs.extend([0; 2]);
        let messages = self.kernel("code_scan_done", inputs, Some(format!("tx0:code-tail:{handle}")))?;
        let request = unique(&messages.sends, 32)?;
        let pending = unique(&messages.sends, 38)?;
        let mut memory = Vec::new();
        for index in 0..(code.len() as u64).div_ceil(32) {
            let row = self.prelude.memory.get(&(5, handle, index)).ok_or_else(|| invalid("scanner did not declare raw code word"))?;
            memory.push(MemoryWord {namespace:5, owner:handle, index, timestamp:row[4], value:row[5..9].try_into().unwrap()});
        }
        let job = json!({"run":request[1],"ticket":request[2],"clock":request[3],"source_namespace":5,
            "source_owner":handle,"source_address":0,"byte_count":code.len(),"memory":memory});
        let execution = hash_slices::execute(self.program, self.names, serde_json::from_value(job.clone())?)?;
        require(execution.report.request == request && execution.report.completion[4..8] == digest,
            "actual code Keccak does not match authenticated account hash")?;
        let completion = execution.report.completion.clone();
        self.record(json!({"kind":"hash","job":job}), None, execution.frames, false)?;
        let mut inputs = pending[1..].to_vec(); inputs.extend(&completion[3..8]); inputs.push(0);
        let messages = self.kernel("code_load_hash_complete", inputs, Some(format!("tx0:code-manifest:{handle}")))?;
        unique(&messages.sends, 40)
    }
}

/// Inputs come from the pinned bundle, independently authenticated parent facts
/// and previously checked S0/P0/Q0 accounting file. This generates advice only.
pub fn generate(program: &Program, names: &[String], bundle: &Value, facts: &Value, boundaries: &Value) -> Result<RootPrelude> {
    generate_with_code_images(program, names, bundle, facts, boundaries, &[])
}

/// Load the root image first, then distinct additional images in deterministic
/// digest-limb order. Every job consumes the actual catalogue cursor and owner
/// frontier, and every completion rejoins that cursor before execution starts.
/// Additional images are witness input data; their later account/manifest links
/// still require complete trie/message closure.
pub fn generate_with_code_images(program: &Program, names: &[String], bundle: &Value, facts: &Value,
    boundaries: &Value, additional_images: &[CodeImage]) -> Result<RootPrelude> {
    require(bundle["source_profile"] == "Ethereum mainnet historical Shanghai; not Osaka"
        && number(&bundle["block"]["number"])? == BLOCK && facts["bundle_sha256"] == BUNDLE_SHA
        && boundaries["bundle_sha256"] == BUNDLE_SHA, "tx0 pinned input identity")?;
    let phase = &boundaries["transactions"][0];
    let transaction = &bundle["transactions"][0]["original_transaction"];
    require(phase["index"] == 0 && phase["transaction_hash"] == transaction["hash"]
        && transaction["from"] == CALLER && transaction["to"] == TARGET,
        "tx0 transaction/phase identity")?;
    let admission: admitted_message::AdmittedMessage = serde_json::from_value(phase["candidate_message"]["admission"].clone())?;
    let caller_address = limbs(&transaction["from"])?;
    let target_address = limbs(&transaction["to"])?;
    require(admission.run == BLOCK * 64 && admission.generation == admission.run && admission.initial_clock == 10
        && admission.gas == 126_817 && admission.value == [0x5a02e6a2,0,0,0]
        && admission.caller == caller_address[..3] && admission.target == target_address[..3]
        && admission.value == limbs(&transaction["value"])?
        && admission.input.bytes == hexadecimal(&transaction["input"])? && admission.input.bytes.len() == 59
        && matches!(admission.kind, admitted_message::MessageKind::Call)
        && phase["before_root"] == bundle["parent_header"]["stateRoot"]
        && serde_json::from_value::<[u64;4]>(phase["candidate_message"]["old_root"].clone())? == limbs(&phase["prepared_root"])?,
        "tx0 actual admitted message")?;
    let normalized = admitted_message::normalize(&admission)?;
    let target = &facts["accounts"][TARGET];
    require(target["exists"] == true && facts["parent_state_root"] == bundle["parent_header"]["stateRoot"],
        "tx0 parent target/account-root identity")?;
    let digest = limbs(&target["code_hash"])?;
    let code = hexadecimal(&bundle["code_by_keccak256"][text(&target["code_hash"])?])?;
    require(!code.is_empty() && code.len() != 23 && code[0] == 0x73, "tx0 actual ordinary nonempty code")?;
    let mut other_images = BTreeMap::new();
    for image in additional_images {
        require(!image.bytes.is_empty(), "empty extra code image")?;
        if image.digest == digest {
            require(image.bytes == code, "conflicting root code image with same digest")?;
        } else if let Some(old) = other_images.insert(image.digest, &image.bytes) {
            require(old == &image.bytes, "conflicting additional images with same digest")?;
        }
    }
    let catalogue_count = other_images.len().checked_add(1).ok_or_else(|| invalid("code catalogue count overflow"))?;
    require(catalogue_count <= u32::MAX as usize, "code catalogue exceeds 32-bit job count")?;
    let sender_balance = limbs(&phase["preparation_changes"][CALLER]["balance"])?;
    let target_balance = limbs(&target["balance"])?;
    let run = admission.run;
    let mut builder = Builder {program, names, prelude:RootPrelude {admission, frames:vec![vec![];names.len()],
        steps:vec![],control:vec![],balance:BTreeMap::new(),memory:BTreeMap::new(),code_handle:0,
        code_handles:BTreeMap::new(),next_owner:FRAME}};
    let mut inputs = normalized.authorization[1..].to_vec();
    inputs.extend([FRAME,1 << 20,1024,1_000_000,1 << 20,1_000_000,catalogue_count as u64,1 << 20]);
    let messages = builder.kernel("root_message_begin", inputs, None)?;
    let pending = unique(&messages.sends, 91)?;
    let mut catalogue = unique(&messages.sends, 94)?;
    for (image_digest, image_bytes) in std::iter::once((digest, &code)).chain(other_images.into_iter()) {
        let mut inputs = catalogue[1..].to_vec();
        inputs.extend([builder.prelude.next_owner,image_bytes.len() as u64]); inputs.extend(image_digest);
        let messages = builder.kernel("root_catalogue_request", inputs, None)?;
        let waiting = unique(&messages.sends, 94)?;
        let ready = builder.load_code(unique(&messages.sends, 36)?, image_bytes, image_digest)?;
        let mut inputs = waiting[1..].to_vec(); inputs.push(ready[3]);
        let messages = builder.kernel("root_catalogue_join", inputs, None)?;
        catalogue = unique(&messages.sends, 94)?;
    }
    builder.prelude.code_handle = builder.prelude.code_handles[&digest];
    let mut inputs = pending[1..].to_vec(); inputs.push(catalogue[4]);
    let messages = builder.kernel("root_catalogue_finish", inputs, None)?;
    let metadata = [number(&target["nonce"])?,builder.prelude.code_handle,code.len() as u64,1];
    let mut inputs = unique(&messages.sends, 91)?[1..].to_vec(); inputs.extend(metadata); inputs.extend(target_balance);
    inputs.extend([0; 8]);
    let messages = builder.kernel("root_call_resolve", inputs, None)?;
    let pending = unique(&messages.sends, 91)?;
    require(pending[1] == 2 && pending[24] == builder.prelude.code_handle && pending[25] == code.len() as u64
        && pending[26..28] == [0,0], "tx0 resolver did not select ordinary code")?;
    let metadata_endpoint = builder.account_endpoint(&builder.prelude.admission.target, 2)?;
    let mut inputs = pending[1..].to_vec(); inputs.extend(sender_balance); inputs.extend(target_balance); inputs.extend(metadata);
    inputs.extend([0,0,metadata_endpoint[10],0]);
    let messages = builder.kernel("root_call_value_distinct", inputs, None)?;
    let messages = builder.kernel("root_frame_call", unique(&messages.sends, 91)?[1..].to_vec(), None)?;
    let pending = unique(&messages.sends, 91)?;
    let raw = builder.prelude.memory.get(&(5,builder.prelude.code_handle,0)).ok_or_else(|| invalid("missing generated first code word"))?.clone();
    let mut inputs = pending[1..].to_vec(); inputs.extend(&raw[5..9]); inputs.push(raw[4]);
    let messages = builder.kernel("root_launch_code", inputs, None)?;
    builder.prelude.control = unique(&messages.sends, 2)?;
    let control = ExecutionControl::from_tuple(&builder.prelude.control)?;
    require(control.dispatch == 0x73 && control.run == run && control.frame == FRAME && control.pc == 1
        && control.gas == 126_817 && control.height == 0 && control.code_size == code.len() as u64 && control.memory_words == 0,
        "generated tx0 initial execution control differs from actual entry")?;
    // Standalone provider promise is replaced with final timestamps when the
    // eventual RootAuxiliary job is assembled; it is not extra public authority.
    let mut inputs = normalized.environment[1..].to_vec(); inputs.extend([0;11]);
    builder.kernel("root_environment_declare", inputs, Some("tx0:environment".into()))?;
    Ok(builder.prelude)
}
