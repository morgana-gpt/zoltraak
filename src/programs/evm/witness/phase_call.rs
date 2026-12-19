//! Existing CALL resolver/entry kernels with genuine current resource inputs.
//! The caller declares requested rows under real demands before execution.
use super::super::resources::{self, Ledger, ResourceKey};
use super::{Fragment, Frames, invalid, phase_empty_transfer, register_outputs, require};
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
fn ram(ns: u64, owner: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace: ns,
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
fn packet(l: &Ledger, tag: u64) -> Result<Vec<u64>> {
    let p = l
        .pending
        .clone()
        .ok_or_else(|| invalid("CALL phase has no actual pending packet"))?;
    require(
        p.first() == Some(&tag) && p.len() == if tag == 28 { 33 } else { 43 },
        "CALL pending packet schema differs",
    )?;
    Ok(p)
}
fn owner(p: &[u64]) -> [u64; 3] {
    p[17..20].try_into().unwrap()
}
fn native(owner: [u64; 3]) -> bool {
    owner[1..] == [0, 0] && ((1..=17).contains(&owner[0]) || owner[0] == 256)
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
        .filter(|(_, name)| name.as_str() == component)
        .map(|(id, _)| id)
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
            row[4] == stamp && row[4] < clock && row[5..9] == [0; 4],
            "CALL append needs coupled genuine cleared triples",
        )?;
    }
    Ok(stamp)
}
fn price(p: &[u64], balance: &[u64], metadata: &[u64], warm: &[u64]) -> u64 {
    let value = p[24..28] != [0; 4];
    let dead = balance[11..15] == [0; 4] && metadata[11] == 0 && metadata[13] == 0;
    (if warm[11] == 1 { 100 } else { 2600 })
        + if value { 9000 } else { 0 }
        + if p[4] == 0xf1 && value && dead {
            25000
        } else {
            0
        }
}
pub fn required_resolve(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let p = packet(l, 28)?;
    let c = ExecutionControl::from_tuple(&l.control)?;
    let o = owner(&p);
    let g = scope(&p);
    require(
        matches!(p[4], 0xf1 | 0xf4 | 0xfa) && p[32] == 0,
        "CALLCODE/failed preparation is not implemented",
    )?;
    let mut keys = BTreeSet::from([
        kv(16, o, g, 0),
        kv(16, o, g, 2),
        kv(14, o, g, 0),
        ram(4, c.frame, 0x101),
        ram(4, c.frame, 0x3d),
    ]);
    if let (Some(b), Some(m), Some(w)) = (
        l.lookup(&kv(16, o, g, 0))?,
        l.lookup(&kv(16, o, g, 2))?,
        l.lookup(&kv(14, o, g, 0))?,
    ) {
        if p[8] >= price(&p, &b, &m, &w) {
            if m[13] != 0 && !native(o) {
                keys.insert(ram(7, m[12], 0));
            }
            if w[11] == 0 {
                let h = l
                    .owned
                    .get(&21)
                    .ok_or_else(|| invalid("missing actual head21"))?;
                for ns in 8..=10 {
                    keys.insert(ram(ns, c.run, h[3]));
                }
            }
        }
    }
    Ok(keys.into_iter().collect())
}
pub fn resolve(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let p = packet(l, 28)?;
    required_resolve(l)?;
    let c = ExecutionControl::from_tuple(&l.control)?;
    let o = owner(&p);
    let g = scope(&p);
    let b = get(l, kv(16, o, g, 0))?;
    let m = get(l, kv(16, o, g, 2))?;
    let w = get(l, kv(14, o, g, 0))?;
    require(
        w[11] <= 1 && w[12..15] == [0; 3] && m[14] == 1,
        "CALL needs Boolean warmth/existing target metadata",
    )?;
    let performed = p[8] >= price(&p, &b, &m, &w);
    let prop = if performed && !native(o) && m[13] != 0 {
        l.read(7, m[12], 0)?.to_vec()
    } else {
        vec![1, 7, m[12], 0, 0, 0, 0, 0, 0]
    };
    let d = l.read(4, c.frame, 0x101)?;
    let n = l.read(4, c.frame, 0x3d)?;
    let h = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("CALL has no actual head21"))?;
    let jt = if performed && w[11] == 0 {
        triple(l, c.run, h[3], p[3])?
    } else {
        0
    };
    let has_value = p[24..28] != [0; 4];
    let touch = matches!(p[4], 0xf1 | 0xfa) && !has_value && m[11] == 0 && m[13] == 0;
    let balance_active = (p[4] == 0xf1 && has_value) || touch;
    let mut args = p[1..].to_vec();
    args.extend(if balance_active {
        b[11..15].to_vec()
    } else {
        vec![0; 4]
    });
    args.extend_from_slice(&m[11..15]);
    args.extend_from_slice(&prop[5..9]);
    args.extend([0; 12]);
    args.extend_from_slice(&d[5..9]);
    args.extend_from_slice(&n[5..9]);
    args.extend([
        if balance_active { b[10] } else { 0 },
        m[10],
        prop[4],
        jt,
        w[10],
        d[4],
        n[4],
        w[11],
        h[3],
        h[2],
    ]);
    require(args.len() == 74, "CALL resolver raw ABI differs")?;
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
    })
}
pub fn required_entry(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let p = packet(l, 29)?;
    if p[32] != 0 {
        return Ok(vec![]);
    }
    if p[34] == 0 && p[35] == 0 {
        return phase_empty_transfer::required_resources(
            &p,
            l.owned.get(&21).ok_or_else(|| invalid("missing head21"))?,
        );
    }
    let c = ExecutionControl::from_tuple(&l.control)?;
    let g = scope(&p);
    let context = [p[13], p[14], p[15] & u64::from(u32::MAX)];
    let mut keys = BTreeSet::from([
        ram(4, c.frame, 0x104),
        kv(16, context, g, 0),
        ram(4, c.frame, 0x33),
        ram(4, c.frame, 0x34),
    ]);
    if p[35] == 0 {
        keys.insert(ram(5, p[33], 0));
    }
    if p[24..28] != [0; 4] {
        keys.insert(kv(16, owner(&p), g, 0));
        keys.insert(kv(16, owner(&p), g, 2));
        let h = l.owned.get(&21).ok_or_else(|| invalid("missing head21"))?;
        let second = h[3]
            .checked_add(1)
            .ok_or_else(|| invalid("journal index overflow"))?;
        for index in [h[3], second] {
            for ns in 8..=10 {
                keys.insert(ram(ns, c.run, index));
            }
        }
    }
    Ok(keys.into_iter().collect())
}
pub fn enter(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let p = packet(l, 29)?;
    required_entry(l)?;
    if p[32] != 0 {
        let (frames, step, messages) = run(program, names, "call_entry_abort", p[1..].to_vec())?;
        let next = resources::unique(&messages.sends, 16)?;
        l.apply(&messages, "call_entry_abort", 16)?;
        return Ok(Fragment {
            frames,
            steps: vec![step],
            report: json!({"phase":"call_abort"}),
            next,
            native_receipt: None,
        });
    }
    if p[34] == 0 && p[35] == 0 {
        let h = l
            .owned
            .get(&21)
            .ok_or_else(|| invalid("empty CALL lacks head21"))?
            .clone();
        let e = phase_empty_transfer::execute(program, names, &p, &h, |key| l.lookup(key))?;
        let messages = validate::word_messages(&program.source, &e.frames)?;
        let next = resources::unique(&messages.sends, 2)?;
        l.apply(&messages, "empty CALL transfer", 2)?;
        return Ok(Fragment {
            frames: e.frames,
            steps: e.steps,
            report: e.report,
            next,
            native_receipt: None,
        });
    }
    let c = ExecutionControl::from_tuple(&l.control)?;
    let g = scope(&p);
    let context = [p[13], p[14], p[15] & u64::from(u32::MAX)];
    let depth = l.read(4, c.frame, 0x104)?.to_vec();
    let balance = get(l, kv(16, context, g, 0))?;
    require(
        depth[6..9] == [0; 3],
        "CALL depth has nonzero reserved limbs",
    )?;
    let amount: &[u64] = &p[24..28];
    let poor = balance[11..15]
        .iter()
        .rev()
        .cmp(amount.iter().rev())
        .is_lt();
    if depth[5] >= 1024 || poor {
        let mut args = p[1..].to_vec();
        args.extend([depth[5], depth[4]]);
        args.extend_from_slice(&balance[11..15]);
        args.push(balance[10]);
        let (frames, step, messages) = run(program, names, "call_entry_soft_failure", args)?;
        let next = resources::unique(&messages.sends, 2)?;
        l.apply(&messages, "call_entry_soft_failure", 2)?;
        return Ok(Fragment {
            frames,
            steps: vec![step],
            report: json!({"phase":"call_soft_failure"}),
            next,
            native_receipt: None,
        });
    }
    let caller = l.read(4, c.frame, 0x33)?;
    let value = l.read(4, c.frame, 0x34)?;
    let allocator = l
        .owned
        .get(&27)
        .ok_or_else(|| invalid("CALL lacks actual allocator27"))?
        .clone();
    let child = allocator[1];
    let rd = l
        .demands
        .get(&(0, c.frame))
        .ok_or_else(|| invalid("CALL lacks actual parent RAM demand"))?;
    let sd = l
        .demands
        .get(&(3, c.frame))
        .ok_or_else(|| invalid("CALL lacks actual parent stack demand"))?;
    require(
        rd[5] == sd[5],
        "CALL parent declaration clock bounds differ",
    )?;
    let code = if p[35] == 1 {
        vec![1, 5, p[33], 0, 0, 0, 0, 0, 0]
    } else {
        l.read(5, p[33], 0)?.to_vec()
    };
    let h = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("CALL lacks actual journal head21"))?;
    let transfer = amount != [0; 4];
    if transfer {
        require(
            p[4] == 0xf1 && context != owner(&p) && p[42] == 1,
            "nonempty transfer needs distinct existing CALL target",
        )?;
    }
    let mut args = p[1..].to_vec();
    args.extend([depth[5], depth[4]]);
    args.extend_from_slice(&balance[11..15]);
    args.push(balance[10]);
    args.extend_from_slice(&caller[5..9]);
    args.push(caller[4]);
    args.extend_from_slice(&value[5..9]);
    args.push(value[4]);
    args.extend([child, rd[4], sd[4], rd[5]]);
    args.extend_from_slice(&code[5..9]);
    args.extend([code[4], 0, h[3]]);
    args.extend([0; 49]);
    args.push(h[2]);
    if transfer {
        let b = get(l, kv(16, owner(&p), g, 0))?;
        let m = get(l, kv(16, owner(&p), g, 2))?;
        require(
            m[11..15] == p[39..43],
            "CALL transfer metadata differs from actual resolver",
        )?;
        args[70..74].copy_from_slice(&b[11..15]);
        args[74] = b[10];
        args[75] = m[10];
        args[112] = triple(l, c.run, h[3], p[3])?;
        args[113] = triple(
            l,
            c.run,
            h[3].checked_add(1)
                .ok_or_else(|| invalid("journal index overflow"))?,
            p[3],
        )?;
    }
    require(args.len() == 120, "CALL entry raw ABI differs")?;
    let name = if transfer {
        "helper_CALL_0xF1_entry_transfer"
    } else {
        "call_entry_plain"
    };
    let (mut frames, step, messages) = run(program, names, name, args)?;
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
    l.apply(&messages, name, next_tag)?;
    let lease = resources::unique(&messages.sends, 25)?;
    require(
        lease == [25, c.run, child] && l.child_leases.insert(child, lease).is_none(),
        "child lease is not fresh actual source output",
    )?;
    Ok(Fragment {
        frames,
        steps,
        report: json!({"phase":"call_enter","child":child,"closing_declarations_pending":true}),
        next,
        native_receipt: None,
    })
}
