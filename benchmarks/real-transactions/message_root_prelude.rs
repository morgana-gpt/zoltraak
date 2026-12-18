//! Actual indexed nonempty-code root prelude for the pinned block.
//! Candidate P_i account/code inputs become authoritative only after complete
//! trie/message closure. No parent-state balance is reused as the current one.
//! The original tx0 helper and its public output types remain unchanged.
use crate::tx0_root_prelude::{BLOCK, BUNDLE_SHA, CodeImage, Frames, RootPrelude};
use rcs::dsl::Program;
use rcs::programs::evm::{
    admitted_message, control::ExecutionControl, copy::MemoryWord, hash_slices, integers, validate,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, message.into())
}
fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn text(value: &Value) -> Result<&str> {
    value
        .as_str()
        .ok_or_else(|| invalid("required tx0 string is missing"))
}
fn hexadecimal(value: &Value) -> Result<Vec<u8>> {
    let value = text(value)?
        .strip_prefix("0x")
        .ok_or_else(|| invalid("missing hex prefix"))?;
    require(value.len() % 2 == 0, "odd-length byte encoding")?;
    (0..value.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&value[index..index + 2], 16)
                .map_err(|_| invalid("invalid hex byte"))
        })
        .collect()
}
fn number(value: &Value) -> Result<u64> {
    let raw = text(value)?
        .strip_prefix("0x")
        .ok_or_else(|| invalid("missing quantity prefix"))?;
    u64::from_str_radix(raw, 16).map_err(|_| invalid("quantity exceeds u64"))
}
fn limbs(value: &Value) -> Result<[u64; 4]> {
    let raw = text(value)?
        .strip_prefix("0x")
        .ok_or_else(|| invalid("missing word prefix"))?;
    require(raw.len() <= 64, "word exceeds 256 bits")?;
    let mut words = [0; 4];
    for (index, word) in words.iter_mut().enumerate() {
        let end = raw.len().saturating_sub(16 * index);
        if end == 0 {
            break;
        }
        let start = end.saturating_sub(16);
        *word =
            u64::from_str_radix(&raw[start..end], 16).map_err(|_| invalid("invalid word limb"))?;
    }
    Ok(words)
}
fn byte_word(bytes: &[u8]) -> [u64; 4] {
    let mut padded = [0; 32];
    padded[..bytes.len()].copy_from_slice(bytes);
    std::array::from_fn(|index| {
        u64::from_be_bytes(padded[24 - 8 * index..32 - 8 * index].try_into().unwrap())
    })
}
fn unique(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    let selected: Vec<_> = rows
        .iter()
        .filter(|row| row.first() == Some(&tag))
        .collect();
    require(
        selected.len() == 1,
        "generated prelude packet tag is not unique",
    )?;
    Ok(selected[0].clone())
}

struct Builder<'a> {
    program: &'a Program,
    names: &'a [String],
    prelude: RootPrelude,
}
impl Builder<'_> {
    fn record(
        &mut self,
        operation: Value,
        replacement_key: Option<String>,
        frames: Frames,
        declares_memory: bool,
    ) -> Result<validate::WordMessages> {
        validate::local_frames(&self.program.source, &frames)?;
        let messages = validate::word_messages(&self.program.source, &frames)?;
        for (rows, delta) in [(&messages.sends, 1), (&messages.receives, -1)] {
            for row in rows {
                *self.prelude.balance.entry(row.clone()).or_default() += delta;
            }
        }
        let mut receives = BTreeMap::<Vec<u64>, usize>::new();
        for row in &messages.receives {
            if row.len() == 9 && row[0] == 1 {
                *receives.entry(row.clone()).or_default() += 1;
            }
        }
        for row in &messages.sends {
            if row.len() == 9 && row[0] == 1 {
                let cancels = receives.get_mut(row).is_some_and(|count| {
                    if *count == 0 {
                        false
                    } else {
                        *count -= 1;
                        true
                    }
                });
                // Equal read/write packets have no history effect. Only the
                // explicit owned declaration producers below may seed such a
                // provisional zero-clock history. An inactive partial tail
                // must never replace the scanner's actual last code word.
                if cancels
                    && (!declares_memory
                        || self
                            .prelude
                            .memory
                            .get(&(row[1], row[2], row[3]))
                            .is_some_and(|old| old != row))
                {
                    continue;
                }
                // Packet enumeration is by physical component, not execution
                // order. Strict resource clocks select the final history.
                let key = (row[1], row[2], row[3]);
                if let Some(old) = self.prelude.memory.get(&key) {
                    require(
                        old[4] != row[4] || old[5..9] == row[5..9],
                        "generated RAM histories disagree at the same clock",
                    )?;
                    if old[4] > row[4] {
                        continue;
                    }
                }
                self.prelude.memory.insert(key, row.clone());
            }
            if row.len() == 2 && row[0] == 27 {
                self.prelude.next_owner = row[1];
            }
        }
        for (destination, mut produced) in self.prelude.frames.iter_mut().zip(frames) {
            destination.append(&mut produced);
        }
        self.prelude
            .steps
            .push(json!({"replacement_key":replacement_key,"operation":operation}));
        Ok(messages)
    }
    fn kernel(
        &mut self,
        component: &str,
        inputs: Vec<u64>,
        replacement_key: Option<String>,
    ) -> Result<validate::WordMessages> {
        let id = self
            .names
            .iter()
            .position(|name| name == component)
            .ok_or_else(|| invalid(format!("missing root-prelude component {component}")))?;
        let execution = self
            .program
            .run(id as u32, &inputs, |_, site, context, count| {
                integers::witness_advice(site, context, count)
            })?;
        let declares_memory = matches!(
            component,
            "code_scan_direct_first"
                | "code_scan_direct_rest"
                | "code_scan_done"
                | "code_load_hash_complete"
                | "root_environment_declare"
        );
        self.record(
            json!({"kind":"kernel","component":component,"inputs":inputs}),
            replacement_key,
            execution.frames,
            declares_memory,
        )
        .map_err(|error| invalid(format!("indexed prelude {component}: {error}")))
    }
    fn account_endpoint(&self, owner: &[u64; 3], key: u64) -> Result<Vec<u64>> {
        let rows: Vec<_> = self
            .prelude
            .balance
            .iter()
            .filter(|(row, count)| {
                **count > 0
                    && row.len() == 15
                    && row[..2] == [1, 16]
                    && row[2..5] == *owner
                    && row[5] == self.prelude.admission.generation
                    && row[6..10] == [key, 0, 0, 0]
            })
            .collect();
        require(
            rows.len() == 1 && *rows[0].1 == 1,
            "account endpoint is not uniquely generated",
        )?;
        Ok(rows[0].0.clone())
    }
    fn load_code(&mut self, request: Vec<u64>, code: &[u8], digest: [u64; 4]) -> Result<Vec<u64>> {
        let handle = self.prelude.next_owner;
        require(
            self.prelude.code_handles.insert(digest, handle).is_none(),
            "duplicate owned code catalogue digest",
        )?;
        let mut inputs = request[1..].to_vec();
        inputs.push(handle);
        let messages = self.kernel("code_load_direct", inputs, None)?;
        let mut cursor = unique(&messages.sends, 37)?;
        while cursor[7] != 0 {
            let index =
                usize::try_from(cursor[6]).map_err(|_| invalid("code index exceeds usize"))?;
            let start = index
                .checked_mul(32)
                .ok_or_else(|| invalid("code index overflow"))?;
            require(start < code.len(), "scanner cursor exceeds actual code")?;
            let mut inputs = cursor[1..9].to_vec();
            inputs.extend(byte_word(&code[start..code.len().min(start + 32)]));
            inputs.extend([0; 4]);
            let name = if index == 0 {
                "code_scan_direct_first"
            } else {
                "code_scan_direct_rest"
            };
            let messages = self.kernel(
                name,
                inputs,
                Some(format!("tx0:code-scan:{handle}:{index}")),
            )?;
            cursor = unique(&messages.sends, 37)?;
        }
        let mut inputs = cursor[1..].to_vec();
        inputs.extend([0; 2]);
        let messages = self.kernel(
            "code_scan_done",
            inputs,
            Some(format!("tx0:code-tail:{handle}")),
        )?;
        let request = unique(&messages.sends, 32)?;
        let pending = unique(&messages.sends, 38)?;
        let mut memory = Vec::new();
        for index in 0..(code.len() as u64).div_ceil(32) {
            let row = self
                .prelude
                .memory
                .get(&(5, handle, index))
                .ok_or_else(|| invalid("scanner did not declare raw code word"))?;
            memory.push(MemoryWord {
                namespace: 5,
                owner: handle,
                index,
                timestamp: row[4],
                value: row[5..9].try_into().unwrap(),
            });
        }
        let job = json!({"run":request[1],"ticket":request[2],"clock":request[3],"source_namespace":5,
            "source_owner":handle,"source_address":0,"byte_count":code.len(),"memory":memory});
        let execution = hash_slices::execute(
            self.program,
            self.names,
            serde_json::from_value(job.clone())?,
        )?;
        require(
            execution.report.request == request && execution.report.completion[4..8] == digest,
            "actual code Keccak does not match authenticated account hash",
        )?;
        let completion = execution.report.completion.clone();
        self.record(
            json!({"kind":"hash","job":job}),
            None,
            execution.frames,
            false,
        )?;
        let mut inputs = pending[1..].to_vec();
        inputs.extend(&completion[3..8]);
        inputs.push(0);
        let messages = self.kernel(
            "code_load_hash_complete",
            inputs,
            Some(format!("tx0:code-manifest:{handle}")),
        )?;
        unique(&messages.sends, 40)
    }
}

/// Generate one indexed root prelude from checked P_i/Q_i provider data.
/// Only ordinary, existing, nonempty-code calls with distinct sender/target are
/// supported here. Missing histories or unsupported shapes are errors. The
/// supplied allocator is the actual input frontier, never a private endpoint.
pub fn generate(
    program: &Program,
    names: &[String],
    bundle: &Value,
    facts: &Value,
    boundaries: &Value,
    checked_data: &Value,
    transaction_index: usize,
    initial_next_owner: u64,
) -> Result<RootPrelude> {
    require(
        bundle["source_profile"] == "Ethereum mainnet historical Shanghai; not Osaka"
            && number(&bundle["block"]["number"])? == BLOCK
            && facts["bundle_sha256"] == BUNDLE_SHA
            && facts["parent_state_root"] == bundle["parent_header"]["stateRoot"]
            && boundaries["bundle_sha256"] == BUNDLE_SHA
            && checked_data["bundle_sha256"] == BUNDLE_SHA
            && checked_data["schema_version"] == 2
            && checked_data["transaction_index"] == transaction_index,
        "indexed prelude pinned provider identity",
    )?;
    let phase = &boundaries["transactions"][transaction_index];
    let transaction = &bundle["transactions"][transaction_index]["original_transaction"];
    require(
        transaction_index < 64
            && phase["index"] == transaction_index
            && phase["transaction_hash"] == transaction["hash"]
            && checked_data["transaction_hash"] == transaction["hash"]
            && checked_data["roots"]["before_transaction"] == phase["before_root"]
            && checked_data["roots"]["prepared_message"] == phase["prepared_root"]
            && checked_data["roots"]["message_result"] == phase["message_root"]
            && checked_data["roots"]["settled_transaction"] == phase["settled_root"],
        "indexed prelude transaction or message-root identity",
    )?;
    let caller_text = text(&transaction["from"])?;
    let target_text = text(&transaction["to"])?;
    require(
        caller_text.len() == 42
            && target_text.len() == 42
            && caller_text == caller_text.to_ascii_lowercase()
            && target_text == target_text.to_ascii_lowercase()
            && caller_text != target_text,
        "indexed nonempty prelude requires canonical distinct caller/target",
    )?;
    let admission: admitted_message::AdmittedMessage =
        serde_json::from_value(phase["candidate_message"]["admission"].clone())?;
    let caller_address = limbs(&transaction["from"])?;
    let target_address = limbs(&transaction["to"])?;
    require(
        admission.run == BLOCK * 64 + transaction_index as u64
            && admission.generation == admission.run
            && admission.initial_clock == 10
            && admission.caller == caller_address[..3]
            && admission.target == target_address[..3]
            && admission.value == limbs(&transaction["value"])?
            && admission.input.bytes == hexadecimal(&transaction["input"])?
            && matches!(admission.kind, admitted_message::MessageKind::Call)
            && serde_json::from_value::<[u64; 4]>(phase["candidate_message"]["old_root"].clone())?
                == limbs(&phase["prepared_root"])?
            && serde_json::from_value::<[u64; 4]>(phase["candidate_message"]["new_root"].clone())?
                == limbs(&phase["message_root"])?
            && initial_next_owner > 0
            && initial_next_owner < (1u64 << 32),
        "indexed actual admission or allocator frontier differs",
    )?;
    let normalized = admitted_message::normalize(&admission)?;
    let target = &checked_data["accounts"][target_text]["before"];
    let caller = &checked_data["accounts"][caller_text]["before"];
    require(
        target["exists"] == true && caller["exists"] == true,
        "indexed root accounts missing from the prepared-state provider",
    )?;
    require(
        caller["balance"] == phase["preparation_changes"][caller_text]["balance"],
        "indexed sender balance is not the post-prepayment balance",
    )?;
    let digest_text = text(&target["code_hash"])?;
    let digest = limbs(&target["code_hash"])?;
    let codes = checked_data["codes"]
        .as_object()
        .ok_or_else(|| invalid("indexed code inventory is missing"))?;
    let code = hexadecimal(
        &codes
            .get(digest_text)
            .ok_or_else(|| invalid("indexed root code image is missing"))?["bytes"],
    )?;
    require(
        !code.is_empty(),
        "indexed nonempty prelude cannot launch empty code",
    )?;
    let mut additional_images = Vec::new();
    for (image_digest, image) in codes {
        let bytes = text(&image["bytes"])?;
        let parsed = CodeImage::from_hex(image_digest, bytes)?;
        require(
            image["length"] == parsed.bytes.len()
                && bundle["code_by_keccak256"][image_digest] == image["bytes"],
            "indexed code inventory differs from pinned byte preimages",
        )?;
        additional_images.push(parsed);
    }
    let mut other_images = BTreeMap::new();
    for image in &additional_images {
        require(!image.bytes.is_empty(), "empty extra code image")?;
        if image.digest == digest {
            require(
                image.bytes == code,
                "conflicting root code image with same digest",
            )?;
        } else if let Some(old) = other_images.insert(image.digest, &image.bytes) {
            require(
                old == &image.bytes,
                "conflicting additional images with same digest",
            )?;
        }
    }
    let catalogue_count = other_images
        .len()
        .checked_add(1)
        .ok_or_else(|| invalid("code catalogue count overflow"))?;
    require(
        catalogue_count <= u32::MAX as usize,
        "code catalogue exceeds 32-bit job count",
    )?;
    let sender_balance = limbs(&caller["balance"])?;
    let target_balance = limbs(&target["balance"])?;
    let run = admission.run;
    let initial_gas = admission.gas;
    let mut builder = Builder {
        program,
        names,
        prelude: RootPrelude {
            admission,
            frames: vec![vec![]; names.len()],
            steps: vec![],
            control: vec![],
            balance: BTreeMap::new(),
            memory: BTreeMap::new(),
            code_handle: 0,
            code_handles: BTreeMap::new(),
            next_owner: initial_next_owner,
        },
    };
    let mut inputs = normalized.authorization[1..].to_vec();
    inputs.extend([
        initial_next_owner,
        1 << 20,
        1024,
        1_000_000,
        1 << 20,
        1_000_000,
        catalogue_count as u64,
        1 << 20,
    ]);
    let messages = builder.kernel("root_message_begin", inputs, None)?;
    let pending = unique(&messages.sends, 91)?;
    let mut catalogue = unique(&messages.sends, 94)?;
    for (image_digest, image_bytes) in
        std::iter::once((digest, &code)).chain(other_images.into_iter())
    {
        let mut inputs = catalogue[1..].to_vec();
        inputs.extend([builder.prelude.next_owner, image_bytes.len() as u64]);
        inputs.extend(image_digest);
        let messages = builder.kernel("root_catalogue_request", inputs, None)?;
        let waiting = unique(&messages.sends, 94)?;
        let ready = builder.load_code(unique(&messages.sends, 36)?, image_bytes, image_digest)?;
        let mut inputs = waiting[1..].to_vec();
        inputs.push(ready[3]);
        let messages = builder.kernel("root_catalogue_join", inputs, None)?;
        catalogue = unique(&messages.sends, 94)?;
    }
    builder.prelude.code_handle = builder.prelude.code_handles[&digest];
    let mut inputs = pending[1..].to_vec();
    inputs.push(catalogue[4]);
    let messages = builder.kernel("root_catalogue_finish", inputs, None)?;
    let metadata = [
        number(&target["nonce"])?,
        builder.prelude.code_handle,
        code.len() as u64,
        1,
    ];
    let mut inputs = unique(&messages.sends, 91)?[1..].to_vec();
    inputs.extend(metadata);
    inputs.extend(target_balance);
    inputs.extend([0; 8]);
    let messages = builder.kernel("root_call_resolve", inputs, None)?;
    let pending = unique(&messages.sends, 91)?;
    require(
        pending[1] == 2
            && pending[24] == builder.prelude.code_handle
            && pending[25] == code.len() as u64
            && pending[26..28] == [0, 0],
        "tx0 resolver did not select ordinary code",
    )?;
    let metadata_endpoint = builder.account_endpoint(&builder.prelude.admission.target, 2)?;
    let messages = if builder.prelude.admission.value == [0; 4] {
        require(
            pending[27] == 0,
            "ordinary nonempty zero-value root unexpectedly needs empty touch",
        )?;
        builder.kernel("root_call_zero_plain", pending[1..].to_vec(), None)?
    } else {
        let mut inputs = pending[1..].to_vec();
        inputs.extend(sender_balance);
        inputs.extend(target_balance);
        inputs.extend(metadata);
        inputs.extend([0, 0, metadata_endpoint[10], 0]);
        builder.kernel("root_call_value_distinct", inputs, None)?
    };
    let messages = builder.kernel(
        "root_frame_call",
        unique(&messages.sends, 91)?[1..].to_vec(),
        None,
    )?;
    let pending = unique(&messages.sends, 91)?;
    let raw = builder
        .prelude
        .memory
        .get(&(5, builder.prelude.code_handle, 0))
        .ok_or_else(|| invalid("missing generated first code word"))?
        .clone();
    let mut inputs = pending[1..].to_vec();
    inputs.extend(&raw[5..9]);
    inputs.push(raw[4]);
    let messages = builder.kernel("root_launch_code", inputs, None)?;
    builder.prelude.control = unique(&messages.sends, 2)?;
    let control = ExecutionControl::from_tuple(&builder.prelude.control)?;
    require(
        control.dispatch == u64::from(code[0])
            && control.run == run
            && control.frame == initial_next_owner
            && control.pc == 1
            && u64::from(control.gas) == initial_gas
            && control.height == 0
            && control.code_size == code.len() as u64
            && control.memory_words == 0,
        "generated indexed initial execution control differs from actual entry",
    )?;
    // Standalone provider promise is replaced with final timestamps when the
    // eventual RootAuxiliary job is assembled; it is not extra public authority.
    let mut inputs = normalized.environment[1..].to_vec();
    inputs.extend([0; 11]);
    builder.kernel(
        "root_environment_declare",
        inputs,
        Some("tx0:environment".into()),
    )?;
    Ok(builder.prelude)
}
