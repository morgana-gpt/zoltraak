//! Constructor target entry and retirement through existing source kernels.
//! Account/lifecycle data must have real providers; this is orchestration of
//! their current resource histories, never a second EVM semantics engine.
use super::super::resources::{self, Ledger, ResourceKey};
use super::phase_creation::{
    self as creation, append, get, head, kernel, kv, owner, packet, ram, scope, triple,
};
use super::{Fragment, invalid, register_outputs, require};
use crate::programs::evm::{declarations, validate};
use crate::{Result, dsl::Program};
use serde_json::json;
use std::collections::BTreeSet;
const EMPTY_HASH: [u64; 4] = [
    0x7bfad8045d85a470,
    0xe500b653ca82273b,
    0x927e7db2dcc703c0,
    0xc5d2460186f7233c,
];
fn target(p: &[u64]) -> [u64; 3] {
    p[30..33].try_into().unwrap()
}
fn collision(m: &[u64], hash: &[u64]) -> bool {
    m[11] != 0 || (hash[11..15] != [0; 4] && hash[11..15] != EMPTY_HASH)
}
fn target_flags(l: &Ledger, p: &[u64]) -> Result<(Vec<u64>, Vec<u64>, Vec<u64>, bool)> {
    let o = target(p);
    let g = scope(p);
    let m = get(l, kv(16, o, g, 2))?;
    let hash = get(l, kv(16, o, g, 1))?;
    let w = get(l, kv(14, o, g, 0))?;
    require(
        m[14] <= 1 && w[11] <= 1 && w[12..15] == [0; 3],
        "constructor target metadata/warmth is noncanonical",
    )?;
    let failed = collision(&m, &hash);
    Ok((m, hash, w, failed))
}
fn marker(l: &Ledger, o: [u64; 3], g: u64, key: u64) -> Result<Vec<u64>> {
    let row = get(l, kv(22, o, g, key))?;
    require(
        row[11] <= 1 && row[12..15] == [0; 3],
        "constructor lifecycle marker is noncanonical",
    )?;
    Ok(row)
}
fn target_journal(
    p: &[u64],
    m: &[u64],
    hash: &[u64],
    w: &[u64],
    created: u64,
    failed: bool,
) -> [bool; 6] {
    [
        w[11] == 0,
        !failed,
        !failed && m[14] == 0 && hash[11..15] != EMPTY_HASH,
        !failed && created == 0,
        !failed && p[17..21] != [0; 4],
        !failed && p[17..21] != [0; 4],
    ]
}
pub(super) fn required_target(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let p = packet(l, 49, 33)?;
    let o = target(&p);
    let g = scope(&p);
    let h = head(l, &p)?;
    let mut keys = BTreeSet::from([kv(16, o, g, 2), kv(16, o, g, 1), kv(14, o, g, 0)]);
    if l.lookup(&kv(16, o, g, 2))?.is_none()
        || l.lookup(&kv(16, o, g, 1))?.is_none()
        || l.lookup(&kv(14, o, g, 0))?.is_none()
    {
        return Ok(keys.into_iter().collect());
    }
    let (m, hash, w, failed) = target_flags(l, &p)?;
    let mut created = 0;
    if !failed {
        keys.insert(kv(22, o, g, 0));
        let Some(c) = l.lookup(&kv(22, o, g, 0))? else {
            return Ok(keys.into_iter().collect());
        };
        created = c[11];
        if p[17..21] != [0; 4] {
            keys.extend([kv(16, owner(&p), g, 0), kv(16, o, g, 0)]);
        }
    }
    if failed || p[26] == 0 {
        keys.extend([ram(4, p[5], 0x101), ram(4, p[5], 0x3d)]);
        if !failed {
            keys.insert(ram(
                3,
                p[5],
                p[9].checked_sub(1)
                    .ok_or_else(|| invalid("empty constructor result height underflow"))?,
            ));
        }
    } else {
        keys.insert(ram(5, p[29], 0));
    }
    let mut index = h[3];
    for active in target_journal(&p, &m, &hash, &w, created, failed) {
        if active {
            for ns in 8..=10 {
                keys.insert(ram(ns, p[1], index));
            }
            index = index
                .checked_add(1)
                .ok_or_else(|| invalid("constructor journal overflow"))?;
        }
    }
    Ok(keys.into_iter().collect())
}
pub(super) fn enter_target(
    program: &Program,
    names: &[String],
    l: &mut Ledger,
) -> Result<Fragment> {
    let p = packet(l, 49, 33)?;
    let o = target(&p);
    let g = scope(&p);
    let h = head(l, &p)?;
    let (m, hash, w, failed) = target_flags(l, &p)?;
    let transfer = p[17..21] != [0; 4];
    let empty = p[26] == 0;
    let mut args = vec![0; 156];
    args[..32].copy_from_slice(&p[1..]);
    args[32..36].copy_from_slice(&m[11..15]);
    args[36..40].copy_from_slice(&hash[11..15]);
    args[40] = w[11];
    args[41..45].copy_from_slice(&[m[10], hash[10], w[10], h[3]]);
    args[155] = h[2];
    let created = if failed {
        0
    } else {
        let c = marker(l, o, g, 0)?;
        args[123] = c[11];
        args[124] = c[10];
        c[11]
    };
    let mut index = h[3];
    for (i, active) in target_journal(&p, &m, &hash, &w, created, failed)
        .into_iter()
        .enumerate()
    {
        if active {
            args[117 + i] = triple(l, &p, index)?;
            index = index
                .checked_add(1)
                .ok_or_else(|| invalid("constructor journal overflow"))?;
        }
    }
    if !failed && transfer {
        let sender = get(l, kv(16, owner(&p), g, 0))?;
        let recipient = get(l, kv(16, o, g, 0))?;
        args[125..129].copy_from_slice(&sender[11..15]);
        args[129] = sender[10];
        args[130..134].copy_from_slice(&recipient[11..15]);
        args[134] = recipient[10];
    }
    if failed || empty {
        let d = l.read(4, p[5], 0x101)?;
        let n = l.read(4, p[5], 0x3d)?;
        args[135..139].copy_from_slice(&d[5..9]);
        args[139] = d[4];
        args[140..144].copy_from_slice(&n[5..9]);
        args[144] = n[4];
        if !failed {
            let slot = l.read(
                3,
                p[5],
                p[9].checked_sub(1)
                    .ok_or_else(|| invalid("empty constructor result height underflow"))?,
            )?;
            require(
                slot[4] == p[2] && slot[5..9] == [0; 4],
                "empty constructor result is not actual reserved zero slot",
            )?;
        }
    } else {
        let allocator = l
            .owned
            .get(&27)
            .ok_or_else(|| invalid("constructor entry lacks actual allocator27"))?;
        require(
            allocator.len() == 2 && allocator[0] == 27,
            "constructor allocator shape",
        )?;
        args[145] = allocator[1];
        let ram = l
            .demands
            .get(&(0, p[5]))
            .ok_or_else(|| invalid("constructor parent has no RAM demand"))?;
        let stack = l
            .demands
            .get(&(3, p[5]))
            .ok_or_else(|| invalid("constructor parent has no stack demand"))?;
        require(
            ram[5] == stack[5],
            "constructor parent declaration clock mismatch",
        )?;
        args[146..149].copy_from_slice(&[ram[4], stack[4], ram[5]]);
        let first = l.read(5, p[29], 0)?;
        args[149..153].copy_from_slice(&first[5..9]);
        args[153] = first[4];
    }
    let name = if failed {
        "creation_target_collision".to_owned()
    } else {
        format!(
            "creation_target_{}_{}",
            if empty { "empty" } else { "entered" },
            if transfer { "transfer" } else { "plain" }
        )
    };
    let (mut frames, step, messages) = kernel(program, names, &name, args)?;
    let mut steps = vec![step];
    if !failed && !empty {
        let child = resources::frontier(&messages.receives, &messages.sends, 27)?[1];
        register_outputs(l, &messages)?;
        let demand = l
            .demands
            .get(&(4, child))
            .ok_or_else(|| invalid("constructor entry emitted no real cold declaration demand"))?
            .clone();
        let mut words = vec![];
        for row in messages
            .receives
            .iter()
            .filter(|r| r.len() == 9 && r[..3] == [1, 4, child])
        {
            require(
                row[4..9] == [0; 5] && !l.memory.contains_key(&(4, child, row[3])),
                "constructor cold input is not fresh/cleared",
            )?;
            words.push(declarations::ScratchWord {
                index: row[3],
                timestamp: 0,
                value: [0; 4],
            });
        }
        let declared = super::declare_scratch(
            program,
            names,
            l,
            declarations::ScratchDeclarationJob {
                run: demand[2],
                namespace: 4,
                owner: child,
                limit: demand[4],
                final_clock: demand[5],
                words,
            },
        )?;
        append(&mut frames, declared.frames)?;
        steps.extend(declared.steps);
        let lease = resources::frontier(&messages.sends, &messages.receives, 25)?;
        require(
            lease == [25, p[1], child, 1] && !l.child_leases.contains_key(&child),
            "constructor lease is not a fresh kind1 source output",
        )?;
        l.apply(&messages, &name, 2)?;
        l.child_leases.insert(child, lease);
    } else {
        l.apply(&messages, &name, 2)?;
    }
    let next = resources::frontier(&messages.sends, &messages.receives, 2)?;
    Ok(Fragment {
        frames,
        steps,
        report: json!({"phase":name,"target":o,"constructor_entered":!failed&&!empty}),
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}

struct Saved {
    halt: Vec<u64>,
    parent: Vec<u64>,
    control: Vec<u64>,
    mark: Vec<u64>,
}
fn saved(l: &Ledger) -> Result<Saved> {
    let h = l
        .pending
        .clone()
        .ok_or_else(|| invalid("constructor return has no owned halt"))?;
    require(
        h.len() == 9 && h[0] == 16 && h[4] <= 2,
        "constructor halt shape/status differs",
    )?;
    require(
        l.child_leases.get(&h[2]) == Some(&vec![25, h[1], h[2], 1]),
        "constructor halt lacks actual kind1 child lease",
    )?;
    let p = l.read(4, h[2], 0x110)?.to_vec();
    let c = l.read(4, h[2], 0x111)?.to_vec();
    let m = l.read(4, h[2], 0x112)?.to_vec();
    require(
        p[4] == c[4]
            && p[4] == m[4]
            && p[4] < h[3]
            && p[5] != 0
            && p[5] != h[2]
            && c[6] != 0
            && m[5..7] == [0, 0]
            && m[8] == 1,
        "constructor saved parent/mark is not an actual common prior history",
    )?;
    Ok(Saved {
        halt: h,
        parent: p,
        control: c,
        mark: m,
    })
}
fn return_head(l: &Ledger, s: &Saved) -> Result<Vec<u64>> {
    let h = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("constructor return lacks journal21"))?
        .clone();
    require(
        h.len() == 4 && h[..2] == [21, s.halt[1]] && h[2] <= s.halt[3] && h[3] >= s.mark[7],
        "constructor return journal identity/mark differs",
    )?;
    Ok(h)
}
fn basic_rejection(h: &[u64]) -> bool {
    h[8] > 24576 || h[8].checked_mul(200).is_none_or(|cost| h[5] < cost)
}
fn first_word(l: &Ledger, h: &[u64]) -> Result<Vec<u64>> {
    require(
        h[6] == h[2] && h[8] != 0,
        "runtime output is not actual child RAM",
    )?;
    Ok(l.read(0, h[2], h[7] / 32)?.to_vec())
}
fn forbidden_prefix(word: &[u64], offset: u64) -> bool {
    let byte = (offset % 32) as usize;
    (word[5 + 3 - byte / 8] >> (8 * (7 - byte % 8))) as u8 == 0xef
}
fn context(l: &Ledger, s: &Saved) -> Result<Vec<u64>> {
    Ok(l.read(4, s.halt[2], 0x102)?.to_vec())
}
fn context_owner(c: &[u64]) -> [u64; 3] {
    [c[5], c[6], c[7] & u64::from(u32::MAX)]
}
fn context_generation(c: &[u64]) -> u64 {
    (c[7] >> 32) | ((c[8] & u64::from(u32::MAX)) << 32)
}
/// Preflight first exposes genuine saved rows and active data/journal keys.
/// Cleared journal triples may be declared only under the existing demand24;
/// their decoded undo-target KV rows always require actual providers.
pub(super) fn required_return(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let s = saved(l)?;
    let h = &s.halt;
    let parent = s.parent[5];
    let mut keys = BTreeSet::from([ram(4, parent, 0x101), ram(4, parent, 0x3d)]);
    let mut rejected = basic_rejection(h);
    if h[4] == 0 && h[8] != 0 && !rejected {
        keys.insert(ram(0, h[2], h[7] / 32));
        let Some(w) = l.lookup(&ram(0, h[2], h[7] / 32))? else {
            return Ok(keys.into_iter().collect());
        };
        rejected = forbidden_prefix(&w, h[7]);
    }
    if h[4] != 0 || rejected {
        let head = return_head(l, &s)?;
        let clock = h[3]
            .checked_add(1)
            .ok_or_else(|| invalid("constructor rollback clock overflow"))?;
        keys.extend(super::rollback::required_resources(
            &[9, h[1], clock, head[3], s.mark[7], h[2]],
            |k| l.lookup(k),
        )?);
    } else {
        keys.extend([
            ram(4, h[2], 0x102),
            ram(4, parent, 0x103),
            ram(4, h[2], 0x103),
            ram(3, parent, s.control[6] - 1),
        ]);
        if h[8] != 0 {
            let end = h[7]
                .checked_add(h[8])
                .ok_or_else(|| invalid("runtime byte range overflow"))?;
            require(end < 1 << 26, "runtime byte range exceeds owned RAM domain")?;
            keys.extend((h[7] / 32..end.div_ceil(32)).map(|i| ram(0, h[2], i)));
            let head = return_head(l, &s)?;
            for i in 0..2 {
                let index = head[3]
                    .checked_add(i)
                    .ok_or_else(|| invalid("runtime journal overflow"))?;
                keys.extend((8..=10).map(|ns| ram(ns, h[1], index)));
            }
            if let Some(c) = l.lookup(&ram(4, h[2], 0x102))? {
                keys.extend([
                    kv(16, context_owner(&c), context_generation(&c), 1),
                    kv(16, context_owner(&c), context_generation(&c), 2),
                ]);
            }
        }
    }
    Ok(keys.into_iter().collect())
}
fn failure_inputs(l: &Ledger, s: &Saved, rejected: bool) -> Result<Vec<u64>> {
    let h = &s.halt;
    let head = return_head(l, s)?;
    let d = l.read(4, s.parent[5], 0x101)?;
    let n = l.read(4, s.parent[5], 0x3d)?;
    let mut a = h[1..].to_vec();
    a.extend_from_slice(&s.parent[5..9]);
    a.extend_from_slice(&s.control[5..9]);
    a.extend([s.mark[7], s.parent[4], d[4], n[4], head[3]]);
    a.extend_from_slice(&d[5..9]);
    a.extend_from_slice(&n[5..9]);
    if rejected {
        if basic_rejection(h) {
            a.extend([0; 5]);
        } else {
            let w = first_word(l, h)?;
            a.extend_from_slice(&w[5..9]);
            a.push(w[4]);
        }
    }
    a.push(head[2]);
    require(
        a.len() == if rejected { 35 } else { 30 },
        "constructor failure raw ABI differs",
    )?;
    Ok(a)
}
fn finish(
    program: &Program,
    l: &mut Ledger,
    s: &Saved,
    frames: super::Frames,
    steps: Vec<serde_json::Value>,
    messages: validate::WordMessages,
    initial: Vec<Vec<u64>>,
    report: serde_json::Value,
) -> Result<Fragment> {
    validate::local_frames(&program.source, &frames)?;
    for row in initial {
        resources::seed_initial(l, row)?;
    }
    let next = resources::frontier(&messages.sends, &messages.receives, 2)?;
    require(
        next.get(4) == Some(&s.parent[5]),
        "constructor retirement resumed another parent",
    )?;
    l.apply(&messages, "constructor retirement", 2)?;
    l.child_leases.remove(&s.halt[2]);
    register_outputs(l, &messages)?;
    Ok(Fragment {
        frames,
        steps,
        report,
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}
fn fail_return(
    program: &Program,
    names: &[String],
    l: &mut Ledger,
    s: &Saved,
    rejected: bool,
) -> Result<Fragment> {
    let name = if rejected {
        "creation_return_rejected"
    } else {
        "creation_return_failure"
    };
    let (mut frames, step, mut messages) =
        kernel(program, names, name, failure_inputs(l, s, rejected)?)?;
    let cursor = resources::frontier(&messages.sends, &messages.receives, 9)?;
    let pending = resources::frontier(&messages.sends, &messages.receives, 50)?;
    require(
        cursor
            == [
                9,
                s.halt[1],
                s.halt[3]
                    .checked_add(1)
                    .ok_or_else(|| invalid("constructor clock overflow"))?,
                return_head(l, s)?[3],
                s.mark[7],
                s.halt[2],
            ],
        "constructor failure emitted another rollback scope",
    )?;
    let undo = super::rollback::execute(program, names, &cursor, |k| l.lookup(k))?;
    let undo_messages = validate::word_messages(&program.source, &undo.frames)?;
    let mut a = pending[1..].to_vec();
    a.push(undo.completion[3]);
    let (joined, join_step, join_messages) =
        kernel(program, names, "creation_return_after_rollback", a)?;
    require(
        join_messages.receives == vec![pending, undo.completion.clone()],
        "constructor rollback completion differs",
    )?;
    append(&mut frames, undo.frames)?;
    append(&mut frames, joined)?;
    creation::merge(&mut messages, undo_messages);
    creation::merge(&mut messages, join_messages);
    let mut steps = vec![step];
    steps.extend(undo.steps);
    steps.push(join_step);
    finish(
        program,
        l,
        s,
        frames,
        steps,
        messages,
        vec![],
        json!({"phase":name,"rollback_completion":undo.completion,"refund_merged":false}),
    )
}
fn success_tail(l: &Ledger, s: &Saved, a: &mut [u64]) -> Result<()> {
    let parent = s.parent[5];
    let result = l.read(3, parent, s.control[6] - 1)?;
    require(
        result[5..9] == [0; 4],
        "constructor result is not actual reserved zero slot",
    )?;
    let d = l.read(4, parent, 0x101)?;
    let n = l.read(4, parent, 0x3d)?;
    let p = l.read(4, parent, 0x103)?;
    let c = l.read(4, s.halt[2], 0x103)?;
    require(
        p[6..9] == [0; 3] && c[6..9] == [0; 3],
        "constructor refunds are not signed scalar histories",
    )?;
    a[24..31].copy_from_slice(&[result[4], d[4], n[4], p[5], p[4], c[5], c[4]]);
    a[31..35].copy_from_slice(&d[5..9]);
    a[35..39].copy_from_slice(&n[5..9]);
    Ok(())
}
fn empty_return(
    program: &Program,
    names: &[String],
    l: &mut Ledger,
    s: &Saved,
) -> Result<Fragment> {
    let h = &s.halt;
    let c = context(l, s)?;
    let mut a = vec![0; 45];
    a[..4].copy_from_slice(&[h[1], h[2], 0, h[3]]);
    a[4..8].copy_from_slice(&s.parent[5..9]);
    a[8..12].copy_from_slice(&s.control[5..9]);
    a[12] = s.mark[7];
    a[17] = h[5];
    a[39] = s.parent[4];
    a[40..44].copy_from_slice(&c[5..9]);
    a[44] = c[4];
    success_tail(l, s, &mut a)?;
    let (frames, step, messages) = kernel(program, names, "creation_return_empty_success", a)?;
    finish(
        program,
        l,
        s,
        frames,
        vec![step],
        messages,
        vec![],
        json!({"phase":"creation_return_empty_success"}),
    )
}
fn install_return(
    program: &Program,
    names: &[String],
    l: &mut Ledger,
    s: &Saved,
) -> Result<Fragment> {
    let h = &s.halt;
    let c = context(l, s)?;
    let word = first_word(l, h)?;
    let mut a = h[1..].to_vec();
    a.extend_from_slice(&s.parent[5..9]);
    a.extend_from_slice(&s.control[5..9]);
    a.extend([s.mark[7], s.parent[4]]);
    a.extend_from_slice(&c[5..9]);
    a.push(c[4]);
    a.extend_from_slice(&word[5..9]);
    a.push(word[4]);
    require(a.len() == 28, "constructor deploy raw ABI differs")?;
    let (mut frames, step, mut messages) =
        kernel(program, names, "creation_return_deploy_start", a)?;
    let pending = resources::frontier(&messages.sends, &messages.receives, 51)?;
    let request = resources::frontier(&messages.sends, &messages.receives, 36)?;
    let preceding: Vec<_> = messages
        .sends
        .iter()
        .filter(|r| r.len() == 9 && r[..4] == [1, 0, h[2], h[7] / 32])
        .cloned()
        .collect();
    require(
        preceding.len() == 1,
        "constructor deploy lost actual first RAM history",
    )?;
    let loaded = creation::code::load(program, names, &request, l, &preceding)?;
    let head = return_head(l, s)?;
    let mut a = vec![0; 78];
    a[..19].copy_from_slice(&pending[1..]);
    a[19] = loaded.ready[4];
    a[20..24].copy_from_slice(&loaded.ready[6..10]);
    success_tail(l, s, &mut a)?;
    a[39] = head[3];
    let hash = get(l, kv(16, context_owner(&c), context_generation(&c), 1))?;
    let meta = get(l, kv(16, context_owner(&c), context_generation(&c), 2))?;
    a[40..44].copy_from_slice(&hash[11..15]);
    a[44..48].copy_from_slice(&meta[11..15]);
    a[48] = hash[10];
    a[49] = meta[10];
    let clock_view = [0, h[1], 0, loaded.ready[3]];
    a[74] = triple(l, &clock_view, head[3])?;
    a[75] = triple(
        l,
        &clock_view,
        head[3]
            .checked_add(1)
            .ok_or_else(|| invalid("runtime journal overflow"))?,
    )?;
    a[76] = loaded.ready[3];
    a[77] = head[2];
    let (installed, install_step, installed_messages) =
        kernel(program, names, "creation_return_install", a)?;
    append(&mut frames, loaded.frames)?;
    append(&mut frames, installed)?;
    creation::merge(&mut messages, loaded.messages);
    creation::merge(&mut messages, installed_messages);
    let mut steps = vec![step];
    steps.extend(loaded.steps);
    steps.push(install_step);
    finish(
        program,
        l,
        s,
        frames,
        steps,
        messages,
        loaded.initial,
        json!({"phase":"creation_return_install","code_ready":loaded.ready,"runtime_code_handle":loaded.ready[4]}),
    )
}
/// All decisions propose an existing source conformation. Actual Program::run,
/// local equations, current resource cut and final MessagePlan validation remain
/// mandatory; a proposed successful deposit never creates a private endpoint.
pub(super) fn return_constructor(
    program: &Program,
    names: &[String],
    l: &mut Ledger,
) -> Result<Fragment> {
    let s = saved(l)?;
    if s.halt[4] != 0 {
        return fail_return(program, names, l, &s, false);
    }
    if s.halt[8] == 0 {
        return empty_return(program, names, l, &s);
    }
    if basic_rejection(&s.halt) || forbidden_prefix(&first_word(l, &s.halt)?, s.halt[7]) {
        return fail_return(program, names, l, &s, true);
    }
    install_return(program, names, l, &s)
}
