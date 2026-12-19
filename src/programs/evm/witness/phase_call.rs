//! Existing CALL resolver/entry kernels with genuine current resource inputs.
//! Soft failures precede empty/nonempty entry. Inactive ABI advice cancels;
//! active resource histories always come from the caller's owned ledger.
use super::super::resources::{self, Ledger, ResourceKey};
use super::{Fragment, Frames, invalid, register_outputs, require};
use crate::programs::evm::{control::ExecutionControl, declarations, integers, validate};
use crate::{Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::BTreeSet;
fn kv(kind: u64, owner: [u64; 3], scope: u64, key: u64) -> ResourceKey {
    ResourceKey::Kv {
        kind,
        owner,
        scope,
        key: [key, 0, 0, 0],
    }
}
fn ram(namespace: u64, owner: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner,
        index,
    }
}
fn get(l: &Ledger, key: ResourceKey) -> Result<Vec<u64>> {
    l.lookup(&key)?
        .ok_or_else(|| invalid(format!("CALL needs actual current history {key:?}")))
}
fn scope(p: &[u64]) -> u64 {
    (p[15] >> 32) | ((p[16] & u64::from(u32::MAX)) << 32)
}
fn owner(p: &[u64]) -> [u64; 3] {
    p[17..20].try_into().unwrap()
}
fn context(p: &[u64]) -> [u64; 3] {
    [p[13], p[14], p[15] & u64::from(u32::MAX)]
}
fn has_value(p: &[u64]) -> bool {
    p[24..28] != [0; 4]
}
fn native(owner: [u64; 3]) -> bool {
    owner[1..] == [0, 0] && ((1..=17).contains(&owner[0]) || owner[0] == 256)
}
fn packet(l: &Ledger, tag: u64) -> Result<Vec<u64>> {
    let p = l
        .pending
        .clone()
        .ok_or_else(|| invalid("CALL phase has no actual pending packet"))?;
    require(
        p.first() == Some(&tag) && p.len() == if tag == 28 { 33 } else { 43 },
        "CALL pending packet schema differs",
    )?;
    require(
        matches!(p[4], 0xf1 | 0xf2 | 0xf4 | 0xfa) && p[32] <= 1 && p[16] >> 33 == 0,
        "CALL packet opcode, failure or context width differs",
    )?;
    let c = ExecutionControl::from_tuple(&l.control)?;
    require(
        p[1] == c.run && p[2] == c.clock && p[5] == c.frame && p[6] == c.code && p[4] == c.dispatch,
        "CALL packet differs from the actual suspended parent control",
    )?;
    if tag == 29 {
        require(
            p[35] <= 1 && p[36] <= 1 && p[42] <= 1,
            "CALL selection bits differ",
        )?;
    }
    Ok(p)
}
fn head(l: &Ledger, p: &[u64]) -> Result<Vec<u64>> {
    let h = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("CALL lacks actual owned journal head21"))?
        .clone();
    require(
        h.len() == 4 && h[..2] == [21, p[1]] && h[2] <= p[3],
        "CALL journal identity/frontier differs",
    )?;
    Ok(h)
}
fn run(
    program: &Program,
    names: &[String],
    component: &str,
    args: Vec<u64>,
) -> Result<(Frames, Value, validate::WordMessages)> {
    require(
        names.len() == program.source.components.len(),
        "CALL component directory differs",
    )?;
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_str() == component)
        .map(|(i, _)| i)
        .collect();
    require(ids.len() == 1, "CALL component is missing or ambiguous")?;
    let e = program.run(ids[0] as u32, &args, |_, site, context, count| {
        integers::witness_advice(site, context, count)
    })?;
    validate::local_frames(&program.source, &e.frames)?;
    let messages = validate::word_messages(&program.source, &e.frames)?;
    Ok((
        e.frames,
        json!({"replacement_key":null,"operation":{"kind":"kernel","component":component,"inputs":args}}),
        messages,
    ))
}
fn triple(l: &Ledger, run: u64, index: u64, clock: u64) -> Result<u64> {
    let stamp = l.read(8, run, index)?[4];
    for ns in 8..=10 {
        let row = l.read(ns, run, index)?;
        require(
            row[4] == stamp && stamp < clock && row[5..9] == [0; 4],
            "CALL append needs coupled genuine cleared triples",
        )?;
    }
    Ok(stamp)
}
fn append_keys(keys: &mut BTreeSet<ResourceKey>, p: &[u64], h: &[u64], count: u64) -> Result<()> {
    for offset in 0..count {
        let index = h[3]
            .checked_add(offset)
            .ok_or_else(|| invalid("CALL journal index overflow"))?;
        for ns in 8..=10 {
            keys.insert(ram(ns, p[1], index));
        }
    }
    Ok(())
}
fn target_balance_active(p: &[u64], m: &[u64]) -> bool {
    (p[4] == 0xf1 && has_value(p))
        || (matches!(p[4], 0xf1 | 0xfa) && !has_value(p) && m[14] == 1 && m[11] == 0 && m[13] == 0)
}
fn price(p: &[u64], balance: [u64; 4], m: &[u64], warm: u64) -> u64 {
    let dead = balance == [0; 4] && m[11] == 0 && m[13] == 0;
    (if warm == 1 { 100 } else { 2600 })
        + if has_value(p) { 9000 } else { 0 }
        + if p[4] == 0xf1 && has_value(p) && dead {
            25000
        } else {
            0
        }
}
fn check_metadata(m: &[u64]) -> Result<()> {
    require(
        m.len() == 15 && m[14] <= 1 && (m[14] != 0 || m[11..15] == [0; 4]),
        "CALL target metadata existence/absence is noncanonical",
    )
}
pub fn required_resolve(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let p = packet(l, 28)?;
    head(l, &p)?;
    // The pessimistic prepare already owns failure1. Every resolver resource
    // pair is inactive except the actual head21, which still advances.
    if p[32] == 1 {
        return Ok(vec![]);
    }
    let o = owner(&p);
    let g = scope(&p);
    let mut keys = BTreeSet::from([
        kv(16, o, g, 2),
        kv(14, o, g, 0),
        ram(4, p[5], 0x101),
        ram(4, p[5], 0x3d),
    ]);
    let (Some(m), Some(w)) = (l.lookup(&kv(16, o, g, 2))?, l.lookup(&kv(14, o, g, 0))?) else {
        return Ok(keys.into_iter().collect());
    };
    check_metadata(&m)?;
    let mut balance = [0; 4];
    if target_balance_active(&p, &m) {
        keys.insert(kv(16, o, g, 0));
        let Some(row) = l.lookup(&kv(16, o, g, 0))? else {
            return Ok(keys.into_iter().collect());
        };
        balance.copy_from_slice(&row[11..15]);
    }
    if p[8] >= price(&p, balance, &m, w[11]) {
        if m[13] != 0 && !native(o) {
            keys.insert(ram(7, m[12], 0));
        }
        if w[11] == 0 {
            append_keys(&mut keys, &p, &head(l, &p)?, 1)?;
        }
    }
    Ok(keys.into_iter().collect())
}
pub fn resolve(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let p = packet(l, 28)?;
    let h = head(l, &p)?;
    let mut args = vec![0; 74];
    args[..32].copy_from_slice(&p[1..]);
    args[72] = h[3];
    args[73] = h[2];
    if p[32] == 0 {
        let o = owner(&p);
        let g = scope(&p);
        let m = get(l, kv(16, o, g, 2))?;
        let w = get(l, kv(14, o, g, 0))?;
        check_metadata(&m)?;
        require(
            w[11] <= 1 && w[12..15] == [0; 3],
            "CALL target warmth is noncanonical",
        )?;
        args[36..40].copy_from_slice(&m[11..15]);
        args[65] = m[10];
        args[68] = w[10];
        args[71] = w[11];
        if target_balance_active(&p, &m) {
            let b = get(l, kv(16, o, g, 0))?;
            args[32..36].copy_from_slice(&b[11..15]);
            args[64] = b[10];
        }
        let performed = p[8] >= price(&p, args[32..36].try_into().unwrap(), &m, w[11]);
        if performed && !native(o) && m[13] != 0 {
            let prop = l.read(7, m[12], 0)?;
            args[40..44].copy_from_slice(&prop[5..9]);
            args[66] = prop[4];
        }
        let d = l.read(4, p[5], 0x101)?;
        let n = l.read(4, p[5], 0x3d)?;
        args[56..60].copy_from_slice(&d[5..9]);
        args[60..64].copy_from_slice(&n[5..9]);
        args[69] = d[4];
        args[70] = n[4];
        if performed && w[11] == 0 {
            args[67] = triple(l, p[1], h[3], p[3])?;
        }
    }
    let (frames, step, messages) = run(program, names, "call_resolve_target", args)?;
    let next_tag = if messages.sends.iter().any(|r| r.first() == Some(&31)) {
        31
    } else {
        29
    };
    let next = resources::unique(&messages.sends, next_tag)?;
    l.apply(&messages, "call_resolve_target", next_tag)?;
    Ok(Fragment {
        frames,
        steps: vec![step],
        report: json!({"phase":"call_resolve","next":next}),
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}
fn poor(balance: &[u64], p: &[u64]) -> bool {
    balance.iter().rev().cmp(p[24..28].iter().rev()).is_lt()
}
fn depth(l: &Ledger, p: &[u64]) -> Result<Vec<u64>> {
    let row = l.read(4, p[5], 0x104)?.to_vec();
    require(
        row[5] <= 1024 && row[6..9] == [0; 3] && row[4] < p[3],
        "CALL depth history/domain differs",
    )?;
    Ok(row)
}
fn transfer(p: &[u64]) -> bool {
    p[4] == 0xf1 && has_value(p) && context(p) != owner(p)
}
fn empty(p: &[u64]) -> bool {
    p[34] == 0 && p[35] == 0
}
fn wrap_touch(p: &[u64], balance: &[u64]) -> bool {
    let mut carry = 0u128;
    let mut zero = true;
    for i in 0..4 {
        let sum = u128::from(balance[i]) + u128::from(p[24 + i]) + carry;
        zero &= sum as u64 == 0;
        carry = sum >> 64;
    }
    zero && p[39] == 0 && p[41] == 0
}
fn marker(l: &Ledger, p: &[u64], key: u64) -> Result<Vec<u64>> {
    let row = get(l, kv(22, owner(p), scope(p), key))?;
    require(
        row[11] <= 1 && row[12..15] == [0; 3] && row[10] < p[3],
        "CALL lifecycle marker is not a current Boolean history",
    )?;
    Ok(row)
}
pub fn required_entry(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let p = packet(l, 29)?;
    if p[32] == 1 {
        return Ok(vec![]);
    }
    let mut keys = BTreeSet::from([ram(4, p[5], 0x104)]);
    let Some(d) = l.lookup(&ram(4, p[5], 0x104))? else {
        return Ok(keys.into_iter().collect());
    };
    require(
        d[5] <= 1024 && d[6..9] == [0; 3],
        "CALL depth is noncanonical",
    )?;
    if d[5] == 1024 {
        return Ok(keys.into_iter().collect());
    }
    let g = scope(&p);
    if has_value(&p) {
        keys.insert(kv(16, context(&p), g, 0));
        let Some(b) = l.lookup(&kv(16, context(&p), g, 0))? else {
            return Ok(keys.into_iter().collect());
        };
        if poor(&b[11..15], &p) {
            return Ok(keys.into_iter().collect());
        }
    }
    let empty = empty(&p);
    let transfers = transfer(&p);
    let touched = p[36] == 1;
    if empty {
        keys.insert(ram(
            3,
            p[5],
            p[9].checked_sub(1)
                .ok_or_else(|| invalid("CALL empty result height underflow"))?,
        ));
    } else {
        if p[4] == 0xf4 {
            keys.extend([ram(4, p[5], 0x33), ram(4, p[5], 0x34)]);
        }
        if p[35] == 0 {
            keys.insert(ram(5, p[33], 0));
        }
    }
    if transfers {
        require(!touched, "CALL transfer cannot also have zero-value touch")?;
        keys.insert(kv(16, owner(&p), g, 0));
        let Some(b) = l.lookup(&kv(16, owner(&p), g, 0))? else {
            return Ok(keys.into_iter().collect());
        };
        let mut count = 2;
        if wrap_touch(&p, &b[11..15]) {
            keys.insert(kv(22, owner(&p), g, 2));
            let Some(t) = l.lookup(&kv(22, owner(&p), g, 2))? else {
                return Ok(keys.into_iter().collect());
            };
            count += u64::from(t[11] == 0);
        } else if p[42] == 0 {
            keys.insert(kv(16, owner(&p), g, 2));
            count += 1;
        }
        append_keys(&mut keys, &p, &head(l, &p)?, count)?;
    } else if touched {
        keys.insert(kv(22, owner(&p), g, 2));
        if owner(&p) == [3, 0, 0] {
            keys.insert(kv(22, owner(&p), g, 3));
        }
        let Some(t) = l.lookup(&kv(22, owner(&p), g, 2))? else {
            return Ok(keys.into_iter().collect());
        };
        append_keys(&mut keys, &p, &head(l, &p)?, u64::from(t[11] == 0))?;
    } else if !empty {
        head(l, &p)?;
    }
    Ok(keys.into_iter().collect())
}
pub fn enter(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let p = packet(l, 29)?;
    if p[32] == 1 {
        let (frames, step, messages) = run(program, names, "call_entry_abort", p[1..].to_vec())?;
        let next = resources::unique(&messages.sends, 16)?;
        l.apply(&messages, "call_entry_abort", 16)?;
        return Ok(Fragment {
            frames,
            steps: vec![step],
            report: json!({"phase":"call_abort"}),
            next,
            native_receipt: None,
            native_receipt_v2: None,
        });
    }
    let depth = depth(l, &p)?;
    // Depth failure disables balance lookup. Zero amount similarly has no
    // funding read: the literal inactive port pair supplies no KV authority.
    let balance = if depth[5] < 1024 && has_value(&p) {
        Some(get(l, kv(16, context(&p), scope(&p), 0))?)
    } else {
        None
    };
    let mut args = vec![0; 120];
    args[..42].copy_from_slice(&p[1..]);
    args[42] = depth[5];
    args[43] = depth[4];
    if let Some(b) = &balance {
        args[44..48].copy_from_slice(&b[11..15]);
        args[48] = b[10];
    }
    if depth[5] == 1024 || balance.as_ref().is_some_and(|b| poor(&b[11..15], &p)) {
        args.truncate(49);
        let (frames, step, messages) = run(program, names, "call_entry_soft_failure", args)?;
        let next = resources::unique(&messages.sends, 2)?;
        l.apply(&messages, "call_entry_soft_failure", 2)?;
        return Ok(Fragment {
            frames,
            steps: vec![step],
            report: json!({"phase":"call_soft_failure"}),
            next,
            native_receipt: None,
            native_receipt_v2: None,
        });
    }
    let empty = empty(&p);
    let transfers = transfer(&p);
    let touched = p[36] == 1;
    require(
        !transfers || !touched,
        "CALL transfer cannot also have zero-value touch",
    )?;
    let observes_head = !empty || transfers || touched;
    let h = if observes_head {
        Some(head(l, &p)?)
    } else {
        None
    };
    if let Some(h) = &h {
        args[69] = h[3];
        args[119] = h[2];
    }
    let mut wrap = false;
    if transfers {
        let b = get(l, kv(16, owner(&p), scope(&p), 0))?;
        args[70..74].copy_from_slice(&b[11..15]);
        args[74] = b[10];
        wrap = wrap_touch(&p, &b[11..15]);
        let h = h.as_ref().unwrap();
        args[112] = triple(l, p[1], h[3], p[3])?;
        args[113] = triple(
            l,
            p[1],
            h[3].checked_add(1)
                .ok_or_else(|| invalid("CALL journal overflow"))?,
            p[3],
        )?;
        let third = if wrap {
            let t = marker(l, &p, 2)?;
            args[115] = t[11];
            args[116] = t[10];
            t[11] == 0
        } else if p[42] == 0 {
            let m = get(l, kv(16, owner(&p), scope(&p), 2))?;
            require(
                m[11..15] == p[39..43],
                "CALL creation metadata differs from actual resolver",
            )?;
            args[75] = m[10];
            true
        } else {
            false
        };
        if third {
            args[114] = triple(
                l,
                p[1],
                h[3].checked_add(2)
                    .ok_or_else(|| invalid("CALL journal overflow"))?,
                p[3],
            )?;
        }
    } else if touched {
        let t = marker(l, &p, 2)?;
        args[115] = t[11];
        args[116] = t[10];
        if t[11] == 0 {
            args[112] = triple(l, p[1], h.as_ref().unwrap()[3], p[3])?;
        }
        if owner(&p) == [3, 0, 0] {
            let r = marker(l, &p, 3)?;
            args[117] = r[11];
            args[118] = r[10];
        }
    }
    let prefix = if transfers {
        format!(
            "helper_CALL_0xF1_entry_{}transfer{}",
            if empty { "empty_" } else { "" },
            if wrap { "_wrap_touch" } else { "" }
        )
    } else {
        format!(
            "call_entry_{}plain{}",
            if empty { "empty_" } else { "" },
            if touched { "_touched" } else { "" }
        )
    };
    if empty {
        let result = l.read(
            3,
            p[5],
            p[9].checked_sub(1)
                .ok_or_else(|| invalid("CALL empty result height underflow"))?,
        )?;
        require(
            result[4] == p[2] && result[5..9] == [0; 4],
            "CALL empty result is not the genuine reserved zero slot",
        )?;
        if !observes_head {
            args.truncate(119);
        }
        let (frames, step, messages) = run(program, names, &prefix, args)?;
        let next = resources::unique(&messages.sends, 2)?;
        l.apply(&messages, &prefix, 2)?;
        return Ok(Fragment {
            frames,
            steps: vec![step],
            report: json!({"phase":"call_empty","component":prefix,"no_child_allocated":true}),
            next,
            native_receipt: None,
            native_receipt_v2: None,
        });
    }
    if p[4] == 0xf4 {
        let caller = l.read(4, p[5], 0x33)?;
        let value = l.read(4, p[5], 0x34)?;
        args[49..53].copy_from_slice(&caller[5..9]);
        args[53] = caller[4];
        args[54..58].copy_from_slice(&value[5..9]);
        args[58] = value[4];
    }
    let allocator = l
        .owned
        .get(&27)
        .ok_or_else(|| invalid("CALL lacks actual allocator27"))?
        .clone();
    require(
        allocator.len() == 2 && allocator[0] == 27 && allocator[1] != 0,
        "CALL allocator schema differs",
    )?;
    let child = allocator[1];
    let rd = l
        .demands
        .get(&(0, p[5]))
        .ok_or_else(|| invalid("CALL lacks actual parent RAM demand"))?;
    let sd = l
        .demands
        .get(&(3, p[5]))
        .ok_or_else(|| invalid("CALL lacks actual parent stack demand"))?;
    require(
        rd[5] == sd[5],
        "CALL parent declaration clock bounds differ",
    )?;
    args[59..63].copy_from_slice(&[child, rd[4], sd[4], rd[5]]);
    if p[35] == 0 {
        let code = l.read(5, p[33], 0)?;
        args[63..67].copy_from_slice(&code[5..9]);
        args[67] = code[4];
    }
    let (mut frames, step, messages) = run(program, names, &prefix, args)?;
    let mut steps = vec![step];
    require(
        resources::unique(&messages.receives, 27)? == allocator,
        "CALL did not consume actual allocator",
    )?;
    register_outputs(l, &messages)?;
    let cold: Vec<_> = messages
        .receives
        .iter()
        .filter(|r| r.len() == 9 && r[..4] == [1, 4, child, r[3]])
        .cloned()
        .collect();
    let demand = l
        .demands
        .get(&(4, child))
        .ok_or_else(|| invalid("entry emitted no actual child cold demand"))?
        .clone();
    let mut words = vec![];
    for row in &cold {
        require(
            row[4..9] == [0; 5] && !l.memory.contains_key(&(4, child, row[3])),
            "child cold history is not fresh cleared source input",
        )?;
        words.push(declarations::ScratchWord {
            index: row[3],
            timestamp: 0,
            value: [0; 4],
        });
    }
    let job = declarations::ScratchDeclarationJob {
        run: demand[2],
        namespace: 4,
        owner: child,
        limit: demand[4],
        final_clock: demand[5],
        words,
    };
    let job_json = json!({"run":job.run,"namespace":job.namespace,"owner":job.owner,"limit":job.limit,"final_clock":job.final_clock,"words":job.words});
    let declared = declarations::execute(program, names, &job)?;
    require(
        declared.report.demand == demand,
        "child declaration consumed a different demand",
    )?;
    for row in &declared.report.initial_memory {
        resources::seed_initial(l, row.clone())?;
    }
    for (saved, visits) in frames.iter_mut().zip(declared.frames) {
        saved.extend(visits);
    }
    steps.push(json!({"replacement_key":format!("scratch:4:{child}"),"operation":{"kind":"scratch_declarations","job":job_json}}));
    let next_tag = if p[35] == 1 { 30 } else { 2 };
    let next = resources::unique(&messages.sends, next_tag)?;
    l.apply(&messages, &prefix, next_tag)?;
    let lease = resources::unique(&messages.sends, 25)?;
    require(
        lease == [25, p[1], child] && l.child_leases.insert(child, lease).is_none(),
        "child lease is not fresh actual source output",
    )?;
    Ok(Fragment {
        frames,
        steps,
        report: json!({"phase":"call_enter","child":child,"closing_declarations_pending":true}),
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}
