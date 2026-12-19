//! Bounded read-only resource observations; modern frontend coverage is explicit.
//! No method receives mutable interpreter, journal or database access.
use crate::db::StrictDb;
use alloy_primitives::{Address, B256, Bytes, U256};
use anyhow::{Context, Result, anyhow, bail, ensure};
use revm::{
    context::{JournalEntry, journal::JournalInner},
    interpreter::{
        CallInputs, CallOutcome, Interpreter, InterpreterAction, interpreter_types::Jumps,
    },
};
type JournaledState = JournalInner<JournalEntry>;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MAX_RANGE_BYTES: usize = 1 << 20;
const MAX_BLOB_BYTES: usize = 64 << 20;
const MAX_RECORDS: usize = 200_000;

#[derive(Clone, Serialize)]
pub struct Key {
    sequence: u64,
    host_frame_id: u64,
    pc: usize,
    opcode: String,
}
struct Range {
    role: &'static str,
    offset: U256,
    length: U256,
    captured: Result<(U256, U256), String>,
    before: Result<Vec<u8>, String>,
}
struct Source {
    role: &'static str,
    data: Result<Bytes, String>,
    offset: U256,
    length: U256,
    zero_padding: bool,
}
#[derive(Clone)]
struct Slot {
    original: U256,
    current: U256,
    cold: bool,
    cached: bool,
    source: &'static str,
}
impl Slot {
    fn value(&self) -> Value {
        json!({"original":format!("{:#x}",self.original),"current":format!("{:#x}",self.current),
            "cold":self.cold,"cached":self.cached,"source":self.source})
    }
}
struct Storage {
    address: Address,
    key: U256,
    new: Option<U256>,
    before: Result<Slot, String>,
    journal_len: usize,
    host_access_after_operand_checks: bool,
}
struct Transient {
    address: Address,
    key: U256,
    new: Option<U256>,
    before: U256,
    present_before: bool,
    transaction_id: usize,
}
struct MemoryCopy {
    source: U256,
    destination: U256,
    length: U256,
    source_before: Result<Vec<u8>, String>,
}
struct Pending {
    key: Key,
    gas: u64,
    memory_len: usize,
    ranges: Vec<Range>,
    sources: Vec<Source>,
    storage: Option<Storage>,
    transient: Option<Transient>,
    memory_copy: Option<MemoryCopy>,
    accounts: Vec<(Address, Result<Value, String>)>,
    operand_error: Option<String>,
}
struct Call {
    parent: Option<u64>,
    origin: Option<Key>,
    input: Bytes,
}
struct Resume {
    origin: Key,
    child: u64,
    offset: usize,
    length: usize,
    output: Bytes,
    copy: bool,
}

pub struct ResourceAdvice {
    initial: super::db::Snapshot,
    records: Vec<Value>,
    blobs: BTreeMap<String, Bytes>,
    blob_bytes: usize,
    pending: BTreeMap<u64, Pending>,
    last: BTreeMap<u64, Key>,
    calls: BTreeMap<u64, Call>,
    resumes: BTreeMap<u64, Resume>,
    transient_keys: BTreeSet<(Address, U256)>,
    error: Option<String>,
}
fn stack(i: &Interpreter, n: usize) -> Result<U256> {
    i.stack
        .data()
        .iter()
        .rev()
        .nth(n)
        .copied()
        .ok_or_else(|| anyhow!("short operand stack"))
}
fn address(word: U256) -> Address {
    Address::from_word(B256::from(word.to_be_bytes::<32>()))
}
fn covering(offset: U256, length: U256) -> Result<(U256, U256)> {
    if length.is_zero() {
        return Ok((offset, U256::ZERO));
    }
    let at: usize = offset
        .try_into()
        .map_err(|_| anyhow!("nonempty range offset exceeds usize"))?;
    let n: usize = length
        .try_into()
        .map_err(|_| anyhow!("range length exceeds usize"))?;
    ensure!(
        n <= MAX_RANGE_BYTES,
        "required range exceeds explicit1MiB cap"
    );
    let end = at
        .checked_add(n)
        .and_then(|v| v.checked_add(31))
        .context("aligned resource endpoint overflow")?
        & !31;
    let start = at & !31;
    let length = end - start;
    ensure!(
        length <= MAX_RANGE_BYTES,
        "required aligned word cover exceeds explicit1MiB cap"
    );
    Ok((U256::from(start), U256::from(length)))
}
fn memory(i: &Interpreter, offset: U256, length: U256, zero_extend: bool) -> Result<Vec<u8>> {
    if length.is_zero() {
        return Ok(vec![]);
    }
    let n: usize = length
        .try_into()
        .map_err(|_| anyhow!("range length exceeds usize"))?;
    ensure!(
        n <= MAX_RANGE_BYTES,
        "required range exceeds explicit1MiB cap"
    );
    let at: usize = offset
        .try_into()
        .map_err(|_| anyhow!("nonempty range offset exceeds usize"))?;
    let end = at
        .checked_add(n)
        .context("resource range endpoint overflow")?;
    let current = i.memory.context_memory();
    ensure!(
        zero_extend || end <= current.len(),
        "executed memory range is unavailable"
    );
    let mut data = vec![0; n];
    if at < current.len() {
        let live = end.min(current.len()) - at;
        data[..live].copy_from_slice(&current[at..at + live]);
    }
    Ok(data)
}
impl ResourceAdvice {
    pub fn new(db: &StrictDb) -> Self {
        Self {
            initial: db.snapshot(),
            records: vec![],
            blobs: BTreeMap::new(),
            blob_bytes: 0,
            pending: BTreeMap::new(),
            last: BTreeMap::new(),
            calls: BTreeMap::new(),
            resumes: BTreeMap::new(),
            transient_keys: BTreeSet::new(),
            error: None,
        }
    }
    fn checked(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) {
        if self.error.is_none() {
            if let Err(e) = f(self) {
                self.error = Some(format!("{e:#}"));
            }
        }
    }
    fn push(&mut self, value: Value) -> Result<()> {
        ensure!(
            self.records.len() < MAX_RECORDS,
            "resource advice exceeds explicit200000-record cap"
        );
        self.records.push(value);
        Ok(())
    }
    fn blob(&mut self, data: Bytes) -> Result<Value> {
        ensure!(
            data.len() <= MAX_RANGE_BYTES,
            "required immutable blob exceeds explicit1MiB cap"
        );
        let sha = hex::encode(Sha256::digest(&data));
        if let Some(old) = self.blobs.get(&sha) {
            ensure!(*old == data, "resource blob digest collision");
        } else {
            self.blob_bytes = self
                .blob_bytes
                .checked_add(data.len())
                .context("resource byte counter overflow")?;
            ensure!(
                self.blob_bytes <= MAX_BLOB_BYTES,
                "resource advice exceeds explicit64MiB blob cap"
            );
            self.blobs.insert(sha.clone(), data.clone());
        }
        Ok(json!({"sha256":sha,"bytes":data.len()}))
    }
    fn slot(&self, j: &JournaledState, address: Address, key: U256) -> Result<Slot> {
        let account = j
            .state
            .get(&address)
            .context("executing storage account not loaded by Revm")?;
        if let Some(slot) = account.storage.get(&key) {
            return Ok(Slot {
                original: if slot.transaction_id == j.transaction_id {
                    slot.original_value
                } else {
                    slot.present_value
                },
                current: slot.present_value,
                cold: slot.is_cold_transaction_id(j.transaction_id),
                cached: true,
                source: "revm_journal_cache",
            });
        }
        ensure!(
            !account.is_created(),
            "CREATE storage lies outside current RCS resource-advice coverage"
        );
        let value = self.initial.storage(address, key)?;
        let cold = !j.warm_addresses.is_storage_warm(&address, &key);
        Ok(Slot {
            original: value,
            current: value,
            cold,
            cached: false,
            source: "immutable_transaction_entry_authenticated_snapshot",
        })
    }
    fn code(&self, j: &JournaledState, target: Address) -> Result<Bytes> {
        let info = if let Some(a) = j.state.get(&target) {
            a.info.clone()
        } else {
            match self.initial.account(target)? {
                Some(a) => a.info,
                None => return Ok(Bytes::new()),
            }
        };
        if let Some(code) = &info.code {
            return Ok(code.original_bytes());
        }
        Ok(self.initial.code(info.code_hash)?)
    }
    fn account(&self, j: &JournaledState, address: Address) -> Result<Value> {
        if let Some(a) = j.state.get(&address) {
            return Ok(
                json!({"source":"revm_journal_cache","balance":format!("{:#x}",a.info.balance),
                "nonce":a.info.nonce,"code_hash":a.info.code_hash,"status_bits":a.status.bits(),
                "cold":a.is_cold_transaction_id(j.transaction_id)}),
            );
        }
        let warm = j.warm_addresses.is_warm(&address);
        Ok(match self.initial.account(address)? {
            Some(a) => {
                json!({"source":"immutable_transaction_entry_snapshot","balance":format!("{:#x}",a.info.balance),
                "nonce":a.info.nonce,"code_hash":a.info.code_hash,"cold":!warm,"loaded_as_not_existing":false})
            }
            None => {
                json!({"source":"authenticated_transaction_entry_absence","balance":"0x0","nonce":0,
                "code_hash":alloy_primitives::keccak256([]),"cold":!warm,"loaded_as_not_existing":true})
            }
        })
    }
    fn optional_account(&self, j: &JournaledState, address: Address) -> Value {
        match self.account(j, address) {
            Ok(value) => value,
            Err(e) => {
                json!({"unavailable":format!("{e:#}"),"host_account_not_loaded":!j.state.contains_key(&address),
                "no_value_inferred":true})
            }
        }
    }
    // Read the actual transaction-local map, including keys erased by rollback.
    // Missing entries mean zero in Revm's tload itself; this is not RCS advice
    // authority and does not install a namespace12 row or assign a circuit clock.
    fn transient_snapshot(&self, j: &JournaledState) -> Value {
        let keys: BTreeSet<_> = self
            .transient_keys
            .iter()
            .copied()
            .chain(j.transient_storage.keys().copied())
            .collect();
        let rows = keys.into_iter().map(|(address, key)| {
            let current = j.transient_storage.get(&(address, key));
            json!({"address":address,"key":format!("{key:#x}"),
                "current":format!("{:#x}",current.copied().unwrap_or_default()),"present":current.is_some()})
        }).collect::<Vec<_>>();
        json!({"journal_transaction_id":j.transaction_id,"rcs_namespace":12,
            "rows":rows,"absent_value":"0x0","source":"revm_transaction_transient_storage",
            "rcs_authority":false})
    }
    fn step_inner(
        &mut self,
        i: &Interpreter,
        j: &JournaledState,
        sequence: u64,
        frame: u64,
    ) -> Result<()> {
        let opcode = i.bytecode.opcode();
        let key = Key {
            sequence,
            host_frame_id: frame,
            pc: i.bytecode.pc(),
            opcode: format!("0x{opcode:02x}"),
        };
        if let Some(resume) = self.resumes.remove(&frame) {
            let data = memory(
                i,
                U256::from(resume.offset),
                U256::from(resume.length),
                false,
            )?;
            ensure!(
                i.return_data.0 == resume.output,
                "parent returndata differs from observed child completion"
            );
            let copied = if resume.copy {
                data.len().min(resume.output.len())
            } else {
                0
            };
            ensure!(
                data[..copied] == resume.output[..copied],
                "parent CALL output insertion differs from child completion"
            );
            let after = self.blob(Bytes::from(data))?;
            self.push(json!({"event":"call_resume","key":resume.origin,"child_host_frame_id":resume.child,
                "resumed_before_key":key,"output_memory_offset":resume.offset,"output_memory_length":resume.length,
                "copied_bytes":copied,"after_completion_blob":after}))?;
        }
        self.last.insert(frame, key.clone());
        if matches!(opcode, 0xf0 | 0xf5 | 0xff) {
            bail!(
                "CREATE/SELFDESTRUCT frontend advice not implemented; actual opcode trace retained"
            );
        }
        if !matches!(opcode,0x20|0x31|0x37|0x39|0x3b..=0x3f|0x47|0x51..=0x55|0x5c..=0x5e|0xa0..=0xa4|0xf1..=0xf4|0xfa|0xfd)
        {
            return Ok(());
        }
        let mut p = Pending {
            key,
            gas: i.gas.remaining(),
            memory_len: i.memory.len(),
            ranges: vec![],
            sources: vec![],
            storage: None,
            transient: None,
            memory_copy: None,
            accounts: vec![],
            operand_error: None,
        };
        // Operand/range failures remain deferred until the real instruction has
        // run. A stack/static/gas rejection must not require unexecuted data.
        let operands = (|| -> Result<()> {
            let mut range = |role, offset, length| {
                let captured = covering(offset, length).map_err(|e| format!("{e:#}"));
                let before = match &captured {
                    Ok((at, n)) => memory(i, *at, *n, true).map_err(|e| format!("{e:#}")),
                    Err(e) => Err(e.clone()),
                };
                p.ranges.push(Range {
                    role,
                    offset,
                    length,
                    captured,
                    before,
                });
            };
            match opcode {
                0x51 | 0x52 => range("word", stack(i, 0)?, U256::from(32)),
                0x53 => range("byte", stack(i, 0)?, U256::from(1)),
                0x5e => {
                    let destination = stack(i, 0)?;
                    let source = stack(i, 1)?;
                    let length = stack(i, 2)?;
                    range("copy_source", source, length);
                    range("copy_destination", destination, length);
                    p.memory_copy = Some(MemoryCopy {
                        source,
                        destination,
                        length,
                        source_before: memory(i, source, length, true)
                            .map_err(|e| format!("{e:#}")),
                    });
                }
                0x20 | 0xa0..=0xa4 | 0xf3 | 0xfd => range("read", stack(i, 0)?, stack(i, 1)?),
                0x37 | 0x39 | 0x3e => {
                    let offset = stack(i, 1)?;
                    let length = stack(i, 2)?;
                    range("copy_destination", stack(i, 0)?, length);
                    let (role, data, zero_padding) = match opcode {
                        0x37 => (
                            "calldata",
                            self.calls
                                .get(&frame)
                                .context("missing checked calldata snapshot")?
                                .input
                                .clone(),
                            true,
                        ),
                        0x39 => ("code", i.bytecode.original_bytes(), true),
                        _ => ("returndata", i.return_data.0.clone(), false),
                    };
                    p.sources.push(Source {
                        role,
                        data: Ok(data),
                        offset,
                        length,
                        zero_padding,
                    });
                }
                0x3c => {
                    range("copy_destination", stack(i, 1)?, stack(i, 3)?);
                    p.sources.push(Source {
                        role: "external_code",
                        data: self
                            .code(j, address(stack(i, 0)?))
                            .map_err(|e| format!("{e:#}")),
                        offset: stack(i, 2)?,
                        length: stack(i, 3)?,
                        zero_padding: true,
                    });
                }
                0xf1 | 0xf2 | 0xf4 | 0xfa => {
                    let first = if matches!(opcode, 0xf1 | 0xf2) { 3 } else { 2 };
                    range("call_input", stack(i, first)?, stack(i, first + 1)?);
                    range("call_output", stack(i, first + 2)?, stack(i, first + 3)?);
                }
                0x54 | 0x55 => {
                    let address = i.input.target_address;
                    let key = stack(i, 0)?;
                    p.storage = Some(Storage {
                        address,
                        key,
                        new: if opcode == 0x55 {
                            Some(stack(i, 1)?)
                        } else {
                            None
                        },
                        before: self.slot(j, address, key).map_err(|e| format!("{e:#}")),
                        journal_len: j.journal.len(),
                        // Fault-path frontier is reported by Trace; no unexecuted access is inferred.
                        host_access_after_operand_checks: false,
                    });
                }
                0x5c | 0x5d => {
                    let address = i.input.target_address;
                    let key = stack(i, 0)?;
                    let new = if opcode == 0x5d {
                        Some(stack(i, 1)?)
                    } else {
                        None
                    };
                    let before = j.transient_storage.get(&(address, key));
                    self.transient_keys.insert((address, key));
                    p.transient = Some(Transient {
                        address,
                        key,
                        new,
                        before: before.copied().unwrap_or_default(),
                        present_before: before.is_some(),
                        transaction_id: j.transaction_id,
                    });
                }
                _ => (),
            }
            let observed = match opcode {
                0x31 | 0x3b | 0x3c | 0x3f => vec![address(stack(i, 0)?)],
                0x47 => vec![i.input.target_address],
                0xf1 | 0xf2 | 0xf4 | 0xfa => vec![i.input.target_address, address(stack(i, 1)?)],
                _ => vec![],
            };
            for address in observed {
                p.accounts.push((
                    address,
                    self.account(j, address).map_err(|e| format!("{e:#}")),
                ));
            }
            Ok(())
        })();
        p.operand_error = operands.err().map(|e| format!("{e:#}"));
        ensure!(
            self.pending.insert(frame, p).is_none(),
            "resource instruction did not receive step_end"
        );
        Ok(())
    }
    pub fn step(&mut self, i: &Interpreter, j: &JournaledState, sequence: u64, frame: Option<u64>) {
        self.checked(|s| {
            s.step_inner(
                i,
                j,
                sequence,
                frame.context("resource step lacks host frame")?,
            )
        });
    }
    fn end_inner(&mut self, i: &Interpreter, j: &JournaledState, frame: u64) -> Result<()> {
        let Some(p) = self.pending.remove(&frame) else {
            return Ok(());
        };
        let executed = match &i.bytecode.action {
            None | Some(InterpreterAction::NewFrame(_)) => true,
            Some(InterpreterAction::Return(r)) => r.result.is_ok() || r.result.is_revert(),
        };
        if !executed {
            self.error
                .get_or_insert_with(|| "fault-path resource access observation is partial".into());
        }
        let mut ranges = vec![];
        let mut sources = vec![];
        if executed {
            ensure!(
                p.operand_error.is_none(),
                "executed resource instruction lacks operands: {:?}",
                p.operand_error
            );
        }
        for r in p.ranges {
            let mut item = json!({"role":r.role,"offset":format!("{:#x}",r.offset),"length":format!("{:#x}",r.length)});
            if executed {
                let (at, n) = r.captured.map_err(|e| anyhow!(e))?;
                item["captured_offset"] = json!(format!("{at:#x}"));
                item["captured_length"] = json!(format!("{n:#x}"));
                item["capture_is_word_aligned_context"] = json!(true);
                let before = r.before.map_err(|e| anyhow!(e))?;
                let after = memory(i, at, n, false)?;
                if p.memory_copy.is_some() && r.role == "copy_destination" && !r.length.is_zero() {
                    let within: usize = (r.offset - at)
                        .try_into()
                        .map_err(|_| anyhow!("MCOPY destination cover offset"))?;
                    let length: usize = r
                        .length
                        .try_into()
                        .map_err(|_| anyhow!("MCOPY destination cover length"))?;
                    let end = within
                        .checked_add(length)
                        .context("MCOPY destination cover overflow")?;
                    ensure!(
                        end <= before.len()
                            && end <= after.len()
                            && before[..within] == after[..within]
                            && before[end..] == after[end..],
                        "MCOPY changed aligned destination neighbors"
                    );
                }
                item["before_blob"] = self.blob(Bytes::from(before))?;
                item["after_immediate_blob"] = self.blob(Bytes::from(after))?;
                item["before_zero_extension_is_vm_initialization"] = json!(true);
            } else {
                item["not_executed"] = json!(true);
                item["deferred_range_error"] = json!(r.before.err());
            }
            ranges.push(item);
        }
        for src in p.sources {
            let mut item = json!({"role":src.role,"offset":format!("{:#x}",src.offset),"length":format!("{:#x}",src.length),"zero_padding":src.zero_padding});
            if executed {
                let data = src.data.map_err(|e| anyhow!(e))?;
                if !src.zero_padding {
                    let at: usize = src
                        .offset
                        .try_into()
                        .map_err(|_| anyhow!("executed returndata offset exceeds usize"))?;
                    let n: usize = src
                        .length
                        .try_into()
                        .map_err(|_| anyhow!("executed returndata length exceeds usize"))?;
                    ensure!(
                        at.checked_add(n).is_some_and(|end| end <= data.len()),
                        "executed returndata source unavailable"
                    );
                }
                item["source_blob"] = self.blob(data)?;
            } else {
                item["not_executed"] = json!(true);
                item["deferred_source_error"] = json!(src.data.err());
            }
            sources.push(item);
        }
        let memory_copy = if let Some(copy) = p.memory_copy {
            let mut item = json!({"source_offset":format!("{:#x}",copy.source),
                "destination_offset":format!("{:#x}",copy.destination),"length":format!("{:#x}",copy.length),
                "source_namespace":0,"destination_namespace":0,
                "same_executing_frame":true,"overlap_semantics":"pre_instruction_source_snapshot"});
            if executed {
                let before = copy.source_before.map_err(|e| anyhow!(e))?;
                ensure!(
                    memory(i, copy.destination, copy.length, false)? == before,
                    "MCOPY destination differs from the actual pre-copy source bytes"
                );
                item["source_before_blob"] = self.blob(Bytes::from(before))?;
                item["copy_observed"] = json!(true);
            } else {
                item["not_executed"] = json!(true);
                item["deferred_source_error"] = json!(copy.source_before.err());
            }
            item
        } else {
            Value::Null
        };
        let transient = if let Some(st) = p.transient {
            ensure!(
                st.transaction_id == j.transaction_id,
                "transient instruction crossed transaction identity"
            );
            let current = j.transient_storage.get(&(st.address, st.key));
            let after = current.copied().unwrap_or_default();
            if executed {
                if let Some(new) = st.new {
                    ensure!(
                        after == new,
                        "TSTORE current transient value differs from operand"
                    );
                } else {
                    ensure!(
                        after == st.before && stack(i, 0)? == st.before,
                        "TLOAD result differs from actual current transient value"
                    );
                }
            }
            json!({"address":st.address,"key":format!("{:#x}",st.key),"new_operand":st.new.map(|v|format!("{v:#x}")),
                "before":{"current":format!("{:#x}",st.before),"present":st.present_before},
                "after":{"current":format!("{after:#x}"),"present":current.is_some()},
                "journal_transaction_id":st.transaction_id,"rcs_namespace":12,"access_observed":executed,
                "source":"revm_transaction_transient_storage","rcs_authority":false})
        } else {
            Value::Null
        };
        let storage = if let Some(st) = p.storage {
            let after = self.slot(j, st.address, st.key);
            let cache = j
                .state
                .get(&st.address)
                .and_then(|a| a.storage.get(&st.key));
            let changed = j.journal.len() > st.journal_len
                || cache.is_some_and(|v| {
                    st.before.as_ref().is_ok_and(|b| {
                        !b.cached
                            || b.cold != v.is_cold_transaction_id(j.transaction_id)
                            || b.current != v.present_value
                    })
                });
            let required = executed || changed || st.host_access_after_operand_checks;
            if required {
                let before = st.before.map_err(|e| anyhow!(e))?;
                let after = after?;
                json!({"address":st.address,"key":format!("{:#x}",st.key),"new_operand":st.new.map(|v|format!("{v:#x}")),
                    "before":before.value(),"after":after.value(),"access_observed":true,"required_despite_fault":!executed})
            } else {
                json!({"address":st.address,"key":format!("{:#x}",st.key),"new_operand":st.new.map(|v|format!("{v:#x}")),
                    "access_observed":false,"before":st.before.ok().map(|v|v.value()),"deferred_missing_data":after.err().map(|e|format!("{e:#}"))})
            }
        } else {
            Value::Null
        };
        let mut accounts = vec![];
        for (address, before) in p.accounts {
            let after = self.account(j, address);
            if executed {
                ensure!(
                    before.is_ok() && after.is_ok(),
                    "executed account access lacks read-only advice"
                );
            }
            accounts.push(json!({"address":address,"before_error":before.as_ref().err(),
                "after_error":after.as_ref().err().map(|e|format!("{e:#}")),"before":before.ok(),"after":after.ok()}));
        }
        self.push(json!({"event":"resource_step","key":p.key,"gas_before":p.gas,"gas_after_opcode":i.gas.remaining(),
            "memory_bytes_before":p.memory_len,"memory_bytes_after_opcode":i.memory.len(),
            "instruction_result":super::trace::instruction_result(i),"operand_error":p.operand_error,
            "memory":ranges,"immutable_sources":sources,"memory_copy":memory_copy,
            "storage":storage,"transient_storage":transient,"accounts":accounts}))
    }
    pub fn step_end(&mut self, i: &Interpreter, j: &JournaledState, frame: Option<u64>) {
        self.checked(|s| s.end_inner(i, j, frame.context("resource step_end lacks frame")?));
    }
    pub fn call(
        &mut self,
        frame: u64,
        parent: Option<u64>,
        inputs: &CallInputs,
        input: Bytes,
        j: &JournaledState,
    ) {
        self.checked(|s| {
            let origin=parent.and_then(|p|s.last.get(&p).cloned());
            let data=s.blob(input.clone())?;
            s.push(json!({"event":"call_start","host_frame_id":frame,"parent_host_frame_id":parent,"origin":origin,
                "code_address":inputs.bytecode_address,"storage_address":inputs.target_address,"caller":inputs.caller,
                "scheme":format!("{:?}",inputs.scheme),"is_static":inputs.is_static,"gas_in":inputs.gas_limit,
                "value":format!("{:#x}",inputs.call_value()),"calldata_blob":data,
                "caller_account":s.optional_account(j,inputs.caller),"target_account":s.optional_account(j,inputs.target_address),
                "return_memory_offset":inputs.return_memory_offset.start,"return_memory_length":inputs.return_memory_offset.len(),
                "transient_storage":s.transient_snapshot(j)}))?;
            ensure!(s.calls.insert(frame,Call {parent,origin,input}).is_none(),"host call frame repeated");Ok(())
        });
    }
    pub fn call_end(
        &mut self,
        frame: Option<u64>,
        inputs: &CallInputs,
        outcome: &CallOutcome,
        j: &JournaledState,
    ) {
        self.checked(|s| {
            let frame=frame.context("resource call_end lacks frame")?;
            let call=s.calls.remove(&frame).context("resource call_end lacks matching start")?;
            let output=s.blob(outcome.result.output.clone())?;
            s.push(json!({"event":"call_end","host_frame_id":frame,"parent_host_frame_id":call.parent,"origin":call.origin,
                "result":format!("{:?}",outcome.result.result),"gas_out":outcome.result.gas.remaining(),
                "refund_counter_before_cap":outcome.result.gas.refunded(),"returndata_blob":output,
                "caller_account":s.optional_account(j,inputs.caller),"target_account":s.optional_account(j,inputs.target_address),
                "return_memory_offset":outcome.memory_offset.start,"return_memory_length":outcome.memory_offset.len(),
                "transient_storage":s.transient_snapshot(j)}))?;
            if let Some(parent)=call.parent {
                let origin=call.origin.context("child call lacks source opcode key")?;
                ensure!(s.resumes.insert(parent,Resume {origin,child:frame,offset:outcome.memory_offset.start,
                    length:outcome.memory_offset.len(),output:outcome.result.output.clone(),
                    copy:outcome.result.result.is_ok()||outcome.result.result.is_revert()}).is_none(),"parent resume repeated");
            }
            Ok(())
        });
    }
    pub fn forbidden_create(&mut self) {
        self.checked(|_| {
            bail!("CREATE frontend advice not implemented; actual opcode trace retained")
        });
    }
    pub fn write(
        self,
        path: &Path,
        index: usize,
        tx_hash: B256,
        input_sha256: &str,
    ) -> Result<bool> {
        let complete = self.error.is_none()
            && self.pending.is_empty()
            && self.calls.is_empty()
            && self.resumes.is_empty();
        let optional_account_gaps = self
            .records
            .iter()
            .map(|r| {
                ["caller_account", "target_account"]
                    .into_iter()
                    .filter(|key| r.get(*key).is_some_and(|v| v.get("unavailable").is_some()))
                    .count()
            })
            .sum::<usize>();
        let blobs = self
            .blobs
            .into_iter()
            .map(|(h, b)| (h, format!("0x{}", hex::encode(b))))
            .collect::<BTreeMap<_, _>>();
        fs::write(
            path.join(format!("resource-advice-{index:02}.json")),
            serde_json::to_vec_pretty(&json!({
            "schema_version":1,"block_input_sha256":input_sha256,
            "transaction_index":index,"transaction_hash":tx_hash,
            "scope":"read-only host resource advice; no RCS clocks, component visits or authenticated witness claim",
            "complete":complete,"error":self.error,"pending_steps":self.pending.len(),"pending_calls":self.calls.len(),
            "complete_scope":"required host byte/storage observations, not a complete RCS resource ledger",
            "optional_unloaded_call_account_snapshots":optional_account_gaps,
            "pending_resumes":self.resumes.len(),"range_limit_bytes":MAX_RANGE_BYTES,"blob_limit_bytes":MAX_BLOB_BYTES,
            "record_limit":MAX_RECORDS,"unique_blob_bytes":self.blob_bytes,"records":self.records,"blobs":blobs}))?,
        )?;
        Ok(complete)
    }
}
