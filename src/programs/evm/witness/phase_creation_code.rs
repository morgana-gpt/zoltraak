//! Existing snapshot/copy/scanner/hash services for creation code. Advice is
//! read only from current RAM. New zero RAM and readonly code rows are emitted
//! by actual demand-bound declarations/scanners, never inferred from a handle.
use super::super::{
    Frames, invalid, require,
    resources::{Ledger, MemoryKey, resource_key},
};
use crate::programs::evm::{
    copy::{self, MemoryWord},
    declarations, hash_slices, validate,
};
use crate::{Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::BTreeMap;
pub(crate) struct Loaded {
    pub frames: Frames,
    pub steps: Vec<Value>,
    pub ready: Vec<u64>,
    pub initial: Vec<Vec<u64>>,
    // Scratch provider frames are retained in the recipe but are not forward
    // memory accesses. Their final endpoints are refreshed by finalization.
    pub messages: validate::WordMessages,
}
pub(crate) fn packet(rows: &[Vec<u64>], tag: u64) -> Result<Vec<u64>> {
    super::super::resources::frontier(rows, &[], tag)
}
struct Loader<'a> {
    program: &'a Program,
    names: &'a [String],
    ledger: &'a Ledger,
    frames: Frames,
    steps: Vec<Value>,
    memory: BTreeMap<MemoryKey, Vec<u64>>,
    initial: BTreeMap<MemoryKey, Vec<u64>>,
    messages: validate::WordMessages,
}
impl Loader<'_> {
    fn read(&self, key: MemoryKey) -> Result<Vec<u64>> {
        self.memory
            .get(&key)
            .or_else(|| self.ledger.memory.get(&key))
            .cloned()
            .ok_or_else(|| invalid(format!("creation code service lacks genuine RAM {key:?}")))
    }
    fn append(&mut self, frames: Frames) -> Result<validate::WordMessages> {
        validate::local_frames(&self.program.source, &frames)?;
        let messages = validate::word_messages(&self.program.source, &frames)?;
        require(
            frames.len() == self.frames.len(),
            "creation code component directory differs",
        )?;
        for (to, visits) in self.frames.iter_mut().zip(frames) {
            to.extend(visits);
        }
        self.messages
            .receives
            .extend(messages.receives.iter().cloned());
        self.messages.sends.extend(messages.sends.iter().cloned());
        Ok(messages)
    }
    fn provider(&mut self, frames: Frames) -> Result<()> {
        validate::local_frames(&self.program.source, &frames)?;
        require(
            frames.len() == self.frames.len(),
            "creation declaration directory differs",
        )?;
        for (to, visits) in self.frames.iter_mut().zip(frames) {
            to.extend(visits);
        }
        Ok(())
    }
    fn kernel(
        &mut self,
        name: &str,
        inputs: Vec<u64>,
        key: Option<String>,
    ) -> Result<validate::WordMessages> {
        let ids: Vec<_> = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_str() == name)
            .map(|(i, _)| i)
            .collect();
        require(ids.len() == 1, "creation code worker is missing/ambiguous")?;
        let execution = self.program.run(ids[0] as u32, &inputs, |_, _, _, _| {
            Err(invalid("unexpected creation code advice"))
        })?;
        let messages = self.append(execution.frames)?;
        self.steps.push(json!({"replacement_key":key,"operation":{"kind":"kernel","component":name,"inputs":inputs}}));
        Ok(messages)
    }
    fn declare_code_rows(&mut self, messages: &validate::WordMessages, handle: u64) -> Result<()> {
        for row in messages.sends.iter().filter(|r| {
            r.len() == 9 && r[0] == 1 && matches!(r[1], 1 | 5 | 7) && r[2] == handle && r[4] == 0
        }) {
            let key = (row[1], row[2], row[3]);
            if let Some(old) = self.memory.get(&key) {
                // The partial final ROM word has an exact dormant zero-tail
                // pair; it must never overwrite its actual scanned bytes.
                if old != row && messages.receives.contains(row) {
                    continue;
                }
                require(
                    old == row,
                    "creation scanner redeclared different code bytes",
                )?;
            } else {
                require(
                    !self.ledger.memory.contains_key(&key),
                    "creation scanner reused a code handle",
                )?;
                self.initial.insert(key, row.clone());
                self.memory.insert(key, row.clone());
            }
        }
        Ok(())
    }
    fn current(&mut self, words: &[MemoryWord]) -> Result<()> {
        for w in words {
            let key = (w.namespace, w.owner, w.index);
            let before = self.read(key)?;
            require(
                w.timestamp >= before[4],
                "creation code RAM clock regressed",
            )?;
            let mut row = vec![1, w.namespace, w.owner, w.index, w.timestamp];
            row.extend(w.value);
            self.memory.insert(key, row);
        }
        Ok(())
    }
}
pub(crate) fn load(
    program: &Program,
    names: &[String],
    request: &[u64],
    ledger: &Ledger,
    preceding_ram: &[Vec<u64>],
) -> Result<Loaded> {
    require(
        request.len() == 8
            && request[0] == 36
            && matches!(request[5], 1 | 3)
            && request[4] <= 49152,
        "creation code service requires actual bounded snapshot36",
    )?;
    let scan_only = request[5] == 3;
    let mut state = Loader {
        program,
        names,
        ledger,
        frames: vec![vec![]; names.len()],
        steps: vec![],
        memory: BTreeMap::new(),
        initial: BTreeMap::new(),
        messages: validate::WordMessages {
            receives: vec![],
            sends: vec![],
        },
    };
    for row in preceding_ram {
        let crate::programs::evm::witness::resources::ResourceKey::Memory {
            namespace,
            owner,
            index,
        } = resource_key(row)?
        else {
            return Err(invalid("creation loader preceding update is not RAM"));
        };
        require(
            namespace == 0,
            "creation loader preceding update is outside source RAM",
        )?;
        let before = state.read((namespace, owner, index))?;
        require(
            row[4] > before[4] && row[5..9] == before[5..9],
            "creation loader preceding source read is not readonly/advancing",
        )?;
        state.memory.insert((namespace, owner, index), row.clone());
    }
    if request[4] == 0 {
        let messages = state.kernel(
            if scan_only {
                "code_load_scan_only_empty"
            } else {
                "code_load_empty"
            },
            request[1..].to_vec(),
            None,
        )?;
        return Ok(Loaded {
            frames: state.frames,
            steps: state.steps,
            ready: packet(&messages.sends, if scan_only { 44 } else { 40 })?,
            initial: vec![],
            messages: state.messages,
        });
    }
    let allocator = ledger
        .owned
        .get(&27)
        .ok_or_else(|| invalid("creation snapshot lacks actual allocator27"))?;
    require(
        allocator.len() == 2 && allocator[0] == 27 && allocator[1] != 0,
        "creation snapshot allocator schema",
    )?;
    let handle = allocator[1];
    require(
        !ledger
            .memory
            .keys()
            .any(|k| matches!(k.0, 0 | 1 | 5 | 7) && k.1 == handle),
        "creation snapshot handle is not fresh",
    )?;
    let mut args = request[1..].to_vec();
    args.push(handle);
    let messages = state.kernel(
        if scan_only {
            "code_load_scan_only_snapshot"
        } else {
            "code_load_snapshot"
        },
        args,
        None,
    )?;
    require(
        packet(&messages.receives, 27)? == *allocator,
        "creation snapshot consumed another allocator",
    )?;
    let waiting = packet(&messages.sends, 39)?;
    let copy_request = packet(&messages.sends, 17)?;
    let demand = packet(&messages.sends, 5)?;
    let word_count = request[4].div_ceil(32);
    require(
        demand == [5, 0, request[1], handle, word_count, u64::MAX],
        "creation snapshot demand differs",
    )?;
    let job = declarations::ScratchDeclarationJob {
        run: request[1],
        namespace: 0,
        owner: handle,
        limit: word_count,
        final_clock: u64::MAX,
        words: (0..word_count)
            .map(|index| declarations::ScratchWord {
                index,
                timestamp: 0,
                value: [0; 4],
            })
            .collect(),
    };
    let encoded = json!({"run":job.run,"namespace":job.namespace,"owner":job.owner,"limit":job.limit,"final_clock":job.final_clock,"words":job.words});
    let declared = declarations::execute(program, names, &job)?;
    require(
        declared.report.demand == demand,
        "creation snapshot declaration differs from actual demand",
    )?;
    for row in &declared.report.initial_memory {
        let crate::programs::evm::witness::resources::ResourceKey::Memory {
            namespace,
            owner,
            index,
        } = resource_key(row)?
        else {
            return Err(invalid("creation declaration is not RAM"));
        };
        let key = (namespace, owner, index);
        state.initial.insert(key, row.clone());
        state.memory.insert(key, row.clone());
    }
    state.provider(declared.frames)?;
    state.steps.push(json!({"replacement_key":format!("scratch:0:{handle}"),"operation":{"kind":"scratch_declarations","job":encoded}}));
    let keys = super::super::phase_copy::required_copy_words(&copy_request)?;
    let mut memory = vec![];
    for key in keys {
        let row = state.read(key)?;
        memory.push(MemoryWord {
            namespace: key.0,
            owner: key.1,
            index: key.2,
            timestamp: row[4],
            value: row[5..9].try_into().unwrap(),
        });
    }
    let encoded = json!({"run":copy_request[1],"token":copy_request[2],"clock":copy_request[3],"source_namespace":copy_request[4],"source_owner":copy_request[5],
        "source_address":copy_request[6],"target_owner":copy_request[7],"target_address":copy_request[8],"byte_count":copy_request[9],"valid_bytes":copy_request[10],"memory":memory});
    let copied = copy::execute(program, names, serde_json::from_value(encoded.clone())?)?;
    require(
        copied.report.initial_cursor == copy_request,
        "creation snapshot copy cursor differs",
    )?;
    for w in &copied.report.initial_memory {
        let row = state.read((w.namespace, w.owner, w.index))?;
        require(
            row[4] == w.timestamp && row[5..9] == w.value,
            "creation copy invented an initial row",
        )?;
    }
    state.current(&copied.report.final_memory)?;
    let completion = copied.report.completion.clone();
    state.append(copied.frames)?;
    state
        .steps
        .push(json!({"replacement_key":null,"operation":{"kind":"copy","job":encoded}}));
    let mut args = waiting[1..6].to_vec();
    args.extend([completion[3], waiting[6]]);
    let messages = state.kernel("code_load_after_copy", args, None)?;
    let mut cursor = packet(&messages.sends, 37)?;
    while cursor[7] != 0 {
        let row = state.read((0, handle, cursor[6]))?;
        let mut args = cursor[1..9].to_vec();
        args.extend_from_slice(&row[5..9]);
        args.extend([0, 0, 0, row[4], request[5]]);
        let messages = state.kernel(
            if cursor[6] == 0 {
                "code_scan_snapshot_first"
            } else {
                "code_scan_snapshot_rest"
            },
            args,
            Some(format!("code-scan:{handle}:{}", cursor[6])),
        )?;
        state.declare_code_rows(&messages, handle)?;
        let after = messages
            .sends
            .iter()
            .find(|r| r.len() == 9 && r[..4] == [1, 0, handle, cursor[6]])
            .ok_or_else(|| invalid("creation scanner lost snapshot history"))?
            .clone();
        state.memory.insert((0, handle, cursor[6]), after);
        cursor = packet(&messages.sends, 37)?;
    }
    let mut args = cursor[1..if scan_only { 9 } else { 10 }].to_vec();
    args.extend([0, 0]);
    let messages = state.kernel(
        if scan_only {
            "code_scan_only_done"
        } else {
            "code_scan_done"
        },
        args,
        Some(format!("code-tail:{handle}")),
    )?;
    state.declare_code_rows(&messages, handle)?;
    let ready = if scan_only {
        packet(&messages.sends, 44)?
    } else {
        let hash_request = packet(&messages.sends, 32)?;
        let pending = packet(&messages.sends, 38)?;
        let mut memory = vec![];
        for index in 0..word_count {
            let row = state.read((5, handle, index))?;
            memory.push(MemoryWord {
                namespace: 5,
                owner: handle,
                index,
                timestamp: row[4],
                value: row[5..9].try_into().unwrap(),
            });
        }
        let encoded = json!({"run":hash_request[1],"ticket":hash_request[2],"clock":hash_request[3],"source_namespace":5,"source_owner":handle,"source_address":0,"byte_count":request[4],"memory":memory});
        let hashed =
            hash_slices::execute(program, names, serde_json::from_value(encoded.clone())?)?;
        require(
            hashed.report.request == hash_request,
            "creation snapshot hash request differs",
        )?;
        for w in &hashed.report.initial_memory {
            let row = state.read((w.namespace, w.owner, w.index))?;
            require(
                row[4] == w.timestamp && row[5..9] == w.value,
                "creation hash invented an initial row",
            )?;
        }
        state.current(&hashed.report.final_memory)?;
        let completion = hashed.report.completion.clone();
        state.append(hashed.frames)?;
        state
            .steps
            .push(json!({"replacement_key":null,"operation":{"kind":"hash","job":encoded}}));
        let mut args = pending[1..].to_vec();
        args.extend_from_slice(&completion[3..8]);
        args.push(0);
        let messages = state.kernel(
            "code_load_hash_complete",
            args,
            Some(format!("code-manifest:{handle}")),
        )?;
        state.declare_code_rows(&messages, handle)?;
        packet(&messages.sends, 40)?
    };
    Ok(Loaded {
        frames: state.frames,
        steps: state.steps,
        ready,
        initial: state.initial.into_values().collect(),
        messages: state.messages,
    })
}
