//! Shared host-only witness routing for account/storage trie components.
//! Matrices and ports remain in the concrete library; this module supplies
//! checked routing advice, actual cached calls and finite resource histories.
use super::trie_shared::{message, run};
use super::{copy::MemoryWord, trie_leaf, trie_nodes, validate};
use crate::dsl::{Execution, Program, Request};
use crate::{Error, ErrorPath, Result};
use serde::Serialize;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};
pub(crate) fn invalid(message: impl Into<Cow<'static, str>>) -> Error {
    Error::must_not_happen(ErrorPath::Witness, message)
}
#[derive(Serialize)]
pub struct TrieViewReport {
    pub summary: Vec<u64>,
    pub decoded: bool,
    pub final_memory: Vec<MemoryWord>,
}
pub(crate) struct RoutedKey {
    pub digest: [u64; 4],
    pub arguments: Vec<u64>,
    pub call_name: &'static str,
    pub call: Option<Execution>,
}
pub(crate) struct ChildWork {
    pub work: Vec<u64>,
    pub selected: Vec<usize>,
}
pub(crate) trait Terminal {
    fn bind(&mut self, engine: &mut Engine<'_>, work: &[u64], key: usize)
    -> Result<Vec<ChildWork>>;
}
pub(crate) fn prepare_key(
    program: &Program,
    names: &[String],
    call_name: &'static str,
    arguments: Vec<u64>,
) -> Result<RoutedKey> {
    let target = names
        .iter()
        .position(|name| name == call_name)
        .ok_or_else(|| invalid("missing secure-key component"))? as u32;
    let call = program.run(target, &arguments, |_, _, _, _| {
        Err(invalid("unexpected secure-key advice"))
    })?;
    validate::local_frames(&program.source, &call.frames)?;
    let digest = call
        .outputs
        .as_slice()
        .try_into()
        .map_err(|_| invalid("secure-key result arity"))?;
    Ok(RoutedKey {
        digest,
        arguments,
        call_name,
        call: Some(call),
    })
}
pub(crate) fn validate_boundary(
    program: &Program,
    frames: &[Vec<Vec<u64>>],
    initial: Vec<Vec<u64>>,
    final_: Vec<Vec<u64>>,
    views: &[TrieViewReport],
) -> Result<()> {
    validate::local_frames(&program.source, frames)?;
    let messages = validate::word_messages(&program.source, frames)?;
    let actual_summaries: BTreeSet<_> = messages
        .sends
        .iter()
        .filter(|t| t.len() == 19 && t[0] == 76)
        .cloned()
        .collect();
    let summaries: BTreeSet<_> = views.iter().map(|v| v.summary.clone()).collect();
    if summaries.len() != views.len() || summaries != actual_summaries {
        return Err(invalid("trie report views differ from original parser76"));
    }
    let decoded_views: BTreeSet<_> = messages
        .sends
        .iter()
        .filter(|t| t.len() == 17 && t[0] == 79)
        .map(|t| t[1])
        .collect();
    let received_raw: BTreeSet<_> = messages
        .receives
        .iter()
        .filter(|t| t.len() == 9 && t[0..2] == [1, 20])
        .cloned()
        .collect();
    let mut raw_latest = BTreeMap::new();
    for tuple in messages
        .sends
        .iter()
        .chain(&messages.receives)
        .filter(|t| t.len() == 9 && t[0..2] == [1, 20])
    {
        raw_latest
            .entry((tuple[2], tuple[3]))
            .and_modify(|stamp: &mut u64| *stamp = (*stamp).max(tuple[4]))
            .or_insert(tuple[4]);
    }
    for view in views {
        let actual_keys: BTreeSet<_> = raw_latest
            .range((view.summary[3], 0)..=(view.summary[3], u64::MAX))
            .filter(|(_, stamp)| **stamp > 0)
            .map(|((_, index), _)| *index)
            .collect();
        let reported_keys: BTreeSet<_> = view.final_memory.iter().map(|word| word.index).collect();
        if actual_keys != reported_keys || reported_keys.len() != view.final_memory.len() {
            return Err(invalid("trie report raw-memory footprint is incomplete"));
        }
        let decoded = decoded_views.contains(&view.summary[3]);
        if decoded != view.decoded {
            return Err(invalid("trie report decoded flag differs from actual79"));
        }
        for word in &view.final_memory {
            let mut expected = vec![1, 20, word.owner, word.index, word.timestamp];
            expected.extend(word.value);
            let latest = raw_latest.get(&(word.owner, word.index)).copied();
            if word.owner != view.summary[3]
                || word.namespace != 20
                || latest != Some(word.timestamp)
                || !received_raw.contains(&expected)
            {
                return Err(invalid(
                    "trie report raw memory differs from final declaration",
                ));
            }
        }
    }
    let width = program
        .source
        .components
        .iter()
        .flat_map(|c| c.left.iter().chain(&c.right))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (rows, sign) in [
        (messages.sends, 1),
        (messages.receives, -1),
        (initial, 1),
        (final_, -1),
    ] {
        for mut row in rows {
            if row.len() > width {
                return Err(invalid("trie traversal boundary width"));
            }
            row.resize(width, 0);
            *balance.entry(row).or_default() += sign;
        }
    }
    if balance.values().any(|&n| n != 0) {
        return Err(invalid(
            "trie traversal root/allocator/KV boundary does not close",
        ));
    }
    Ok(())
}
pub(crate) fn nibble(value: &[u64], position: usize) -> u64 {
    let bit = 252 - 4 * position;
    (value[bit / 64] >> (bit % 64)) & 15
}
pub(crate) fn shift(value: &[u64], count: usize) -> [u64; 4] {
    if count >= 64 {
        return [0; 4];
    }
    let bits = 4 * count;
    let words = bits / 64;
    let tail = bits % 64;
    std::array::from_fn(|i| {
        if i < words {
            0
        } else {
            (value[i - words] << tail)
                | if tail != 0 && i > words {
                    value[i - words - 1] >> (64 - tail)
                } else {
                    0
                }
        }
    })
}
pub(crate) fn order(value: [u64; 4]) -> [u64; 4] {
    [value[3], value[2], value[1], value[0]]
}
fn same_opaque(a: &[u64], b: &[u64]) -> bool {
    matches!(a[0], 1 | 2) && a[0..3] == b[0..3] && a[4..8] == b[4..8]
}
pub(crate) fn packet(context: &[u64], old: &[u64], new: &[u64]) -> Vec<u64> {
    let mut result = vec![81];
    result.extend(context);
    result.extend(old);
    result.extend(new);
    result
}
fn rlp_extent(bytes: &[u8], at: usize) -> Result<(usize, usize)> {
    let prefix = *bytes
        .get(at)
        .ok_or_else(|| invalid("truncated trie node route"))?;
    let (header, length) = match prefix {
        0..=127 => (0, 1),
        128..=183 => (1, usize::from(prefix - 128)),
        192..=247 => (1, usize::from(prefix - 192)),
        184 | 248 => (
            2,
            usize::from(
                *bytes
                    .get(at + 1)
                    .ok_or_else(|| invalid("truncated RLP route"))?,
            ),
        ),
        185 | 249 => (
            3,
            256 * usize::from(
                *bytes
                    .get(at + 1)
                    .ok_or_else(|| invalid("truncated RLP route"))?,
            ) + usize::from(
                *bytes
                    .get(at + 2)
                    .ok_or_else(|| invalid("truncated RLP route"))?,
            ),
        ),
        _ => return Err(invalid("unsupported trie node route extent")),
    };
    if at
        .checked_add(header + length)
        .is_none_or(|end| end > bytes.len())
    {
        return Err(invalid("trie node route exceeds bytes"));
    }
    Ok((header, length))
}
/// This only selects advice. The actual RLP/HP components check all syntax.
fn node_hint(bytes: &[u8]) -> Result<(u64, Vec<u64>)> {
    if bytes == [0x80] {
        return Ok((0, vec![]));
    }
    let (header, length) = rlp_extent(bytes, 0)?;
    if header == 0 || bytes[0] < 0xc0 || header + length != bytes.len() {
        return Err(invalid("trie route needs an outer list"));
    }
    let mut fields = vec![];
    let mut at = header;
    while at < bytes.len() {
        let (h, l) = rlp_extent(bytes, at)?;
        fields.push((at, h, l));
        at += h + l;
    }
    if fields.len() == 17 {
        return Ok((1, vec![]));
    }
    if fields.len() != 2 {
        return Err(invalid("trie node route arity"));
    }
    let (at, h, l) = fields[0];
    if l == 0 {
        return Err(invalid("empty compact-path route"));
    }
    let encoded = &bytes[at + h..at + h + l];
    let flag = encoded[0] >> 4;
    if flag > 3 {
        return Err(invalid("invalid compact-path route flag"));
    }
    let mut path = vec![];
    if flag & 1 != 0 {
        path.push(u64::from(encoded[0] & 15));
    }
    for byte in &encoded[1..] {
        path.extend([u64::from(byte >> 4), u64::from(byte & 15)]);
    }
    Ok((if flag & 2 != 0 { 3 } else { 2 }, path))
}

#[derive(Clone)]
pub(crate) struct LeafInfo {
    pub(crate) summary: Vec<u64>,
    pub(crate) values: [u64; 13],
}
struct View {
    summary: Vec<u64>,
    references: Vec<trie_nodes::ReferenceHistoryRecord>,
    memory: Vec<MemoryWord>,
    demand: Option<Vec<u64>>,
    leaf: Option<LeafInfo>,
}
pub(crate) struct Engine<'a> {
    program: &'a Program,
    names: &'a [String],
    pub(crate) frames: Vec<Vec<Vec<u64>>>,
    run: u64,
    pub(crate) next_owner: u64,
    next_ticket: u64,
    preimages: &'a dyn super::trie_storage::NodePreimageSource,
    views: BTreeMap<u64, View>,
    pub(crate) keys: Vec<RoutedKey>,
}
impl<'a> Engine<'a> {
    pub(crate) fn new(
        program: &'a Program,
        names: &'a [String],
        run: u64,
        next_owner: u64,
        preimages: &'a dyn super::trie_storage::NodePreimageSource,
        keys: Vec<RoutedKey>,
    ) -> Self {
        Self {
            program,
            names,
            run,
            next_owner,
            next_ticket: 1,
            preimages,
            keys,
            frames: vec![vec![]; names.len()],
            views: BTreeMap::new(),
        }
    }
    pub(crate) fn run_work<T: Terminal>(
        &mut self,
        work: Vec<u64>,
        selected: &[usize],
        terminal: &mut T,
    ) -> Result<()> {
        self.traverse(work, selected, 0, terminal)
    }

    pub(crate) fn invoke(&mut self, name: &str, args: &[u64]) -> Result<validate::WordMessages> {
        run(self.program, self.names, &mut self.frames, name, args)
    }
    fn source(
        &self,
        cursor: &[u64],
        context: &[u64],
        selected: &[usize],
        shared: bool,
        branch_lookahead: bool,
    ) -> Result<trie_nodes::NodeParseSource> {
        match cursor[0] {
            1 => {
                let digest: [u64; 4] = cursor[4..8].try_into().unwrap();
                Ok(trie_nodes::NodeParseSource::Hash {
                    bytes: self
                        .preimages
                        .get(&digest)
                        .ok_or_else(|| invalid(format!(
                            "missing hashed trie-node preimage: digest=0x{:016x}{:016x}{:016x}{:016x}, run={}, role={}, owner={:?}, generation={}, depth={}, selected={}, cursor={:?}, shared={}, branch_lookahead={}",
                            digest[3], digest[2], digest[1], digest[0], context[0], context[1], &context[2..5], context[5], context[6], selected.len(), cursor, shared, branch_lookahead
                        )))?
                        .to_vec(),
                    expected_digest: digest,
                })
            }
            2 => {
                let mut bytes = vec![];
                for limb in cursor[4..8].iter().rev() {
                    bytes.extend(limb.to_be_bytes());
                }
                let size = usize::try_from(cursor[2]).map_err(|_| invalid("inline route size"))?;
                if size == 0 || size >= 32 {
                    return Err(invalid("inline trie route size"));
                }
                Ok(trie_nodes::NodeParseSource::Inline {
                    bytes: bytes[..size].to_vec(),
                })
            }
            _ => Err(invalid("storage opener requires an opaque cursor")),
        }
    }
    fn parse(
        &mut self,
        cursor: &[u64],
        context: &[u64],
        selected: &[usize],
        shared: bool,
        branch_lookahead: bool,
    ) -> Result<Vec<u64>> {
        let source = self.source(cursor, context, selected, shared, branch_lookahead)?;
        let bytes = match &source {
            trie_nodes::NodeParseSource::Hash { bytes, .. }
            | trie_nodes::NodeParseSource::Inline { bytes } => bytes,
        };
        if bytes.is_empty() || bytes.len() > 532 {
            return Err(invalid("trie node exceeds bounded parser domain"));
        }
        let (kind, path) = node_hint(bytes)?;
        let depth = context[6] as usize;
        if kind == 1 && depth == 64 {
            return Err(invalid("storage branch at terminal depth"));
        }
        let needs_leaf = kind == 3
            && (!shared
                || selected.iter().any(|&i| {
                    path.len() == 64 - depth
                        && path
                            .iter()
                            .enumerate()
                            .all(|(j, &n)| nibble(&self.keys[i].digest, depth + j) == n)
                }));
        let mut closing = vec![];
        let cache_stamp = if branch_lookahead {
            0
        } else if kind == 1 && shared {
            closing = vec![0; 16];
            for &i in selected {
                closing[nibble(&self.keys[i].digest, depth) as usize] = 1;
            }
            0
        } else {
            1
        };
        let ticket = self.next_ticket;
        self.next_ticket = self
            .next_ticket
            .checked_add(1)
            .ok_or_else(|| invalid("trie parser ticket overflow"))?;
        let parsed = trie_nodes::execute_open(
            self.program,
            self.names,
            trie_nodes::NodeParseJob {
                run: self.run,
                ticket,
                next_owner: self.next_owner,
                source,
                cache_final_timestamp: cache_stamp,
                cache_final_timestamps: closing,
                leaf_view_final_timestamp: u64::from(needs_leaf),
            },
        )?;
        let s = parsed.report.summary.clone();
        if s[7] != kind {
            return Err(invalid("host node route differs from actual parser"));
        }
        self.next_owner = parsed.report.allocator_after[1];
        let references = parsed.report.cache_initial.clone();
        let (frames, memory, demand, leaf) = if needs_leaf {
            let decoded = trie_leaf::decode_parsed_open(
                self.program,
                self.names,
                parsed,
                if context[1] == 1 {
                    trie_leaf::LeafRole::Account
                } else {
                    trie_leaf::LeafRole::Storage
                },
                1,
                true,
            )?;
            let mut values = [0; 13];
            values[0] = decoded.report.leaf_initial.nonce;
            values[1..5].copy_from_slice(&decoded.report.leaf_initial.balance_or_storage);
            values[5..9].copy_from_slice(&decoded.report.leaf_initial.storage_root);
            values[9..13].copy_from_slice(&decoded.report.leaf_initial.code_hash);
            (
                decoded.frames,
                decoded.report.final_memory,
                decoded.report.declaration_demand,
                Some(LeafInfo {
                    summary: s.clone(),
                    values,
                }),
            )
        } else {
            (
                parsed.frames,
                parsed.report.final_memory,
                parsed.report.declaration_demand,
                None,
            )
        };
        for (saved, part) in self.frames.iter_mut().zip(frames) {
            saved.extend(part);
        }
        if self
            .views
            .insert(
                s[3],
                View {
                    summary: s.clone(),
                    references,
                    memory,
                    demand,
                    leaf,
                },
            )
            .is_some()
        {
            return Err(invalid("trie parser reused a view ID"));
        }
        Ok(s)
    }
    fn reference(&self, view: u64, field: u64) -> Result<Vec<u64>> {
        let reference = self
            .views
            .get(&view)
            .and_then(|v| v.references.iter().find(|r| r.field_index == field))
            .ok_or_else(|| invalid("missing actual trie reference history"))?;
        let mut data = vec![reference.reference_kind, reference.inline_size];
        data.extend(reference.payload);
        Ok(data)
    }
    fn open(&mut self, work: Vec<u64>, selected: &[usize]) -> Result<Vec<u64>> {
        let context = &work[1..21];
        let old = &work[21..29];
        let new = &work[29..37];
        if same_opaque(old, new) {
            let s = self.parse(old, context, selected, true, false)?;
            let mut args = context.to_vec();
            args.extend([s[2], s[3], s[4], s[5], s[7], s[8]]);
            args.extend(&s[9..19]);
            args.extend([old[3], new[3]]);
            return message(
                &self
                    .invoke(
                        if old[0] == 1 {
                            "trie_shared_open_hash"
                        } else {
                            "trie_shared_open_inline"
                        },
                        &args,
                    )?
                    .sends,
                81,
            );
        }
        let mut current = work;
        for old_side in [true, false] {
            let at = if old_side { 21 } else { 29 };
            if !matches!(current[at], 1 | 2) {
                continue;
            }
            let context = current[1..21].to_vec();
            let cursor = current[at..at + 8].to_vec();
            let s = self.parse(&cursor, &context, selected, false, false)?;
            let mut args = context;
            args.extend(if old_side {
                &current[29..37]
            } else {
                &current[21..29]
            });
            args.extend([s[2], s[3], s[4], s[5], s[7], s[8]]);
            args.extend(&s[9..19]);
            args.push(cursor[3]);
            let name = format!(
                "trie_side_open_{}_{}",
                if old_side { "old" } else { "new" },
                if cursor[0] == 1 { "hash" } else { "inline" }
            );
            current = message(&self.invoke(&name, &args)?.sends, 81)?;
        }
        Ok(current)
    }
    fn normalize(&mut self, work: Vec<u64>) -> Result<Vec<u64>> {
        let exhausted = |at| work[at] == 4 && work[at + 2] == 0;
        let shared = exhausted(21) && exhausted(29) && work[22] == work[30];
        let old_side = exhausted(21);
        let view = work[if old_side { 22 } else { 30 }];
        let hint = self.reference(view, 0)?;
        let mut args = work[1..21].to_vec();
        if !shared {
            args.extend(if old_side {
                &work[29..37]
            } else {
                &work[21..29]
            });
        }
        args.push(view);
        args.extend(hint);
        message(
            &self
                .invoke(
                    if shared {
                        "trie_extension_exhaust_shared"
                    } else if old_side {
                        "trie_extension_exhaust_old"
                    } else {
                        "trie_extension_exhaust_new"
                    },
                    &args,
                )?
                .sends,
            81,
        )
    }
    pub(crate) fn leaf(&self, view: u64) -> Result<LeafInfo> {
        self.views
            .get(&view)
            .and_then(|v| v.leaf.clone())
            .ok_or_else(|| invalid("trie route requires an actual decoded leaf"))
    }
    fn metadata(summary: &[u64]) -> Vec<u64> {
        let mut fields = vec![summary[2], summary[4], summary[5], summary[6], summary[8]];
        fields.extend(&summary[9..19]);
        fields
    }
    fn frontier<T: Terminal>(&mut self, work: Vec<u64>, terminal: &mut T) -> Result<()> {
        let old = &work[21..29];
        let new = &work[29..37];
        let mut args = work[1..12].to_vec();
        if old[0] == 0 && new[0] == 0 {
            self.invoke("trie_frontier_empty", &args)?;
            return Ok(());
        }
        if same_opaque(old, new) && old[3] & 1 == 0 && new[3] & 1 == 0 {
            if old[0] == 1 {
                args.extend(&old[4..8]);
                args.extend([old[3], new[3]]);
                self.invoke("trie_frontier_hash", &args)?;
            } else {
                args.push(old[2]);
                args.extend(&old[4..8]);
                self.invoke("trie_frontier_inline", &args)?;
            }
            return Ok(());
        }
        if matches!(old[0], 1 | 2) || matches!(new[0], 1 | 2) {
            let opened = self.open(work, &[])?;
            return self.traverse(opened, &[], 0, terminal);
        }
        if old[0] == 3 && new[0] == 3 && old[1] == new[1] {
            args.push(old[1]);
            self.invoke("trie_frontier_branch", &args)?;
            return Ok(());
        }
        if old[0] == 5 && new[0] == 5 {
            if old[1] == new[1] {
                args.extend([old[1], old[2]]);
                args.extend(&old[4..8]);
                self.invoke("trie_frontier_leaf", &args)?;
            } else {
                let a = self.leaf(old[1])?;
                let b = self.leaf(new[1])?;
                args.extend([old[1], new[1]]);
                args.extend(&old[4..8]);
                args.extend(Self::metadata(&a.summary));
                args.extend(Self::metadata(&b.summary));
                args.extend(a.values);
                self.invoke("trie_frontier_leaf_pair", &args)?;
            }
            return Ok(());
        }
        if old[0] == 4 && new[0] == 4 {
            let shared = old[1] == new[1];
            let hint = self.reference(old[1], 0)?;
            let mut child = vec![hint[0], 0, hint[1], 1];
            child.extend(&hint[2..6]);
            let summary = self.parse(&child, &work[1..21], &[], true, true)?;
            args.push(old[1]);
            if !shared {
                args.push(new[1]);
            }
            args.push(old[2]);
            args.extend(&old[4..8]);
            args.extend([summary[2], summary[3], summary[4], summary[5]]);
            args.extend(&summary[15..19]);
            let name = format!(
                "trie_extension_compare_{}_{}",
                if shared { "shared" } else { "distinct" },
                if child[0] == 1 { "hash" } else { "inline" }
            );
            self.invoke(&name, &args)?;
            return Ok(());
        }
        if old[0] == 3 && new[0] == 3 {
            return self.split(work, &[], terminal);
        }
        Err(invalid("unequal or unsupported zero-key storage frontier"))
    }
    pub(crate) fn invoke_cached(
        &mut self,
        name: &str,
        args: &[u64],
        key_index: usize,
    ) -> Result<validate::WordMessages> {
        let arguments_expected = self.keys[key_index].arguments.clone();
        let target = self
            .names
            .iter()
            .position(|n| n == self.keys[key_index].call_name)
            .ok_or_else(|| invalid("missing secure-key component"))? as u32;
        let mut cached = self.keys[key_index].call.take();
        let component =
            self.names
                .iter()
                .position(|n| n == &name)
                .ok_or_else(|| invalid("missing trie terminal component"))? as u32;
        let part = self
            .program
            .run_with(component, &args, |_, request, needed, frames| {
                let Request::Call {
                    target: actual_target,
                    arguments,
                } = request
                else {
                    return Err(invalid("unexpected trie terminal advice"));
                };
                let call = cached
                    .take()
                    .ok_or_else(|| invalid("repeated secure-key call"))?;
                if *actual_target != target
                    || arguments.as_slice() != arguments_expected.as_slice()
                    || needed != 4
                    || call.outputs.len() != 4
                {
                    return Err(invalid("cached secure-key target/arguments/arity mismatch"));
                }
                for (saved, produced) in frames.iter_mut().zip(call.frames) {
                    saved.extend(produced);
                }
                Ok(Some(call.outputs))
            })?;
        if cached.is_some() {
            return Err(invalid("unused secure-key execution"));
        }
        validate::local_frames(&self.program.source, &part.frames)?;
        let messages = validate::word_messages(&self.program.source, &part.frames)?;
        for (saved, produced) in self.frames.iter_mut().zip(part.frames) {
            saved.extend(produced);
        }
        Ok(messages)
    }
    fn split<T: Terminal>(
        &mut self,
        work: Vec<u64>,
        selected: &[usize],
        terminal: &mut T,
    ) -> Result<()> {
        let old = &work[21..29];
        let new = &work[29..37];
        let depth = work[7] as usize;
        let mut groups: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        for &i in selected {
            groups
                .entry(nibble(&self.keys[i].digest, depth))
                .or_default()
                .push(i);
        }
        let position = |digit| {
            let first = groups.keys().next() == Some(&digit);
            let last = groups.keys().next_back() == Some(&digit);
            if first && last {
                "only"
            } else if first {
                "first"
            } else if last {
                "last"
            } else {
                "middle"
            }
        };
        let shared = old[0] == 3 && new[0] == 3 && old[1] == new[1];
        let paired = old[0] == 3 && new[0] == 3 && !shared;
        let mut begin = work[1..21].to_vec();
        if shared {
            begin.push(old[1])
        } else if paired {
            begin.extend([old[1], new[1]])
        } else {
            begin.extend(&work[21..37])
        }
        let stem = if shared {
            "trie_shared_branch"
        } else if paired {
            "trie_branch_pair"
        } else {
            "trie_mixed_branch"
        };
        let flag = if shared {
            82
        } else if paired {
            83
        } else {
            84
        };
        let mut cursor = message(&self.invoke(&format!("{stem}_begin"), &begin)?.sends, flag)?;
        let mut children = vec![];
        for digit in 0..16 {
            let group = groups.get(&digit);
            if shared && group.is_none() {
                continue;
            }
            let old_ref = if old[0] == 3 {
                self.reference(old[1], digit)?
            } else {
                vec![0; 6]
            };
            let new_ref = if new[0] == 3 {
                self.reference(new[1], digit)?
            } else {
                vec![0; 6]
            };
            let hint = if old[0] == 3 { &old_ref } else { &new_ref };
            let mut args = cursor[1..].to_vec();
            let name = if let Some(group) = group {
                let count = group.len() as u64;
                let first = shift(&self.keys[group[0]].digest, depth + 1);
                let last = shift(&self.keys[*group.last().unwrap()].digest, depth + 1);
                if shared {
                    args.push(digit);
                }
                args.push(count);
                args.extend(first);
                args.extend(last);
                if paired {
                    args.extend(&old_ref);
                    args.extend(&new_ref)
                } else {
                    args.extend(hint)
                }
                format!("{stem}_child_{}", position(digit))
            } else if paired {
                args.extend(&old_ref);
                "trie_branch_pair_skip".to_owned()
            } else {
                let present = |parent: &[u64], reference: &[u64]| {
                    parent[0] == 3 && reference[0] != 0
                        || matches!(parent[0], 4 | 5) && nibble(&parent[4..8], 0) == digit
                };
                if present(old, &old_ref) && present(new, &new_ref) {
                    args.extend(hint);
                    "trie_mixed_branch_child_zero".to_owned()
                } else {
                    "trie_mixed_branch_skip_empty".to_owned()
                }
            };
            let messages = self.invoke(&name, &args)?;
            cursor = message(&messages.sends, flag)?;
            for child in messages.sends.into_iter().filter(|t| t[0] == 81) {
                children.push((child, group.cloned().unwrap_or_default()));
            }
        }
        let mut finish = cursor[1..].to_vec();
        if shared {
            finish.pop();
        } else if paired {
            finish.truncate(22)
        } else {
            finish.truncate(36)
        }
        self.invoke(&format!("{stem}_finish"), &finish)?;
        for (child, group) in children {
            self.traverse(child, &group, 0, terminal)?;
        }
        Ok(())
    }
    fn traverse<T: Terminal>(
        &mut self,
        work: Vec<u64>,
        selected: &[usize],
        transitions: usize,
        terminal: &mut T,
    ) -> Result<()> {
        if transitions > 260
            || work.len() != 37
            || work[7] > 64
            || work[12] != selected.len() as u64
        {
            return Err(invalid("trie traversal depth/count/progress limit"));
        }
        // Equality of the full authenticated extension cursors closes an
        // unchanged zero-key subtree before exhaustion creates a new child
        // obligation. The actual cached parent reference is still read0→1;
        // this cannot consume an opaque cursor carrying expected-branch1.
        if selected.is_empty() && work[21] == 4 && work[24] == 0 && work[21..29] == work[29..37] {
            let old = &work[21..29];
            let mut args = work[1..12].to_vec();
            args.extend([old[1], old[2]]);
            args.extend(&old[4..8]);
            args.extend(self.reference(old[1], 0)?);
            self.invoke("trie_frontier_extension_shared", &args)?;
            return Ok(());
        }
        // A new branch can preserve the child of an old extension whose last
        // nibble was just consumed. Close that unchanged, unselected child
        // before normalizing the OLD extension introduces an opening debt.
        // The NEW cursor is an ordinary reference to the exact cached child;
        // expected-branch cursors and new extensions retain their checks.
        let old = &work[21..29];
        let new = &work[29..37];
        if selected.is_empty()
            && old[0] == 4
            && old[2..4] == [0, 0]
            && old[4..8] == [0; 4]
            && matches!(new[0], 1 | 2)
            && new[1] == 0
            && new[3] == 0
        {
            let reference = self.reference(old[1], 0)?;
            let mut expected = vec![new[0], new[2]];
            expected.extend(&new[4..8]);
            if reference == expected {
                let mut args = work[1..12].to_vec();
                args.push(old[1]);
                if new[0] == 2 {
                    args.push(new[2]);
                }
                args.extend(&new[4..8]);
                self.invoke(
                    if new[0] == 1 {
                        "trie_frontier_old_extension_hash"
                    } else {
                        "trie_frontier_old_extension_inline"
                    },
                    &args,
                )?;
                return Ok(());
            }
        }
        if (work[21] == 4 && work[23] == 0) || (work[29] == 4 && work[31] == 0) {
            let next = self.normalize(work)?;
            return self.traverse(next, selected, transitions + 1, terminal);
        }
        if selected.is_empty() {
            return self.frontier(work, terminal);
        }
        if matches!(work[21], 1 | 2) || matches!(work[29], 1 | 2) {
            let next = self.open(work, selected)?;
            return self.traverse(next, selected, transitions + 1, terminal);
        }
        let depth = work[7] as usize;
        if depth == 64 {
            if selected.len() != 1 {
                return Err(invalid("secure storage key collision"));
            }
            for child in terminal.bind(self, &work, selected[0])? {
                self.traverse(child.work, &child.selected, 0, terminal)?;
            }
            return Ok(());
        }
        if work[21] != 3 && work[29] != 3 {
            let mut common = 64 - depth;
            for at in [21, 29] {
                if matches!(work[at], 4 | 5) {
                    common = common.min(work[at + 2] as usize);
                }
            }
            for offset in 0..common {
                let digit = nibble(&self.keys[selected[0]].digest, depth + offset);
                if selected
                    .iter()
                    .any(|&i| nibble(&self.keys[i].digest, depth + offset) != digit)
                    || [21, 29].iter().any(|&at| {
                        matches!(work[at], 4 | 5) && nibble(&work[at + 4..at + 8], offset) != digit
                    })
                {
                    common = offset;
                    break;
                }
            }
            if common > 0 {
                let messages = self.invoke(&format!("trie_jump_{common}"), &work[1..])?;
                return self.traverse(
                    message(&messages.sends, 81)?,
                    selected,
                    transitions + 1,
                    terminal,
                );
            }
        }
        self.split(work, selected, terminal)
    }
    pub(crate) fn close_views(&mut self) -> Result<Vec<TrieViewReport>> {
        let mut reports = vec![];
        let views = std::mem::take(&mut self.views);
        for (_, view) in views {
            if let Some(d) = &view.demand {
                let mut cursor = 0;
                for chunk in view.memory.chunks(8) {
                    let mut args = vec![d[2], d[3], cursor, d[4], u64::MAX];
                    for word in chunk {
                        args.extend([word.index, word.timestamp]);
                        args.extend(word.value);
                    }
                    self.invoke(&format!("declare_node_{}", chunk.len()), &args)?;
                    cursor = chunk.last().unwrap().index + 1;
                }
                self.invoke("declare_anchor_20", &[d[2], d[3], cursor, d[4], u64::MAX])?;
            }
            reports.push(TrieViewReport {
                summary: view.summary,
                decoded: view.leaf.is_some(),
                final_memory: view.memory,
            });
        }
        Ok(reports)
    }
}
