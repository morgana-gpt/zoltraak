//! Scheduling for the authored CREATE/CREATE2 resource bodies. The source
//! kernels own opcode semantics; this module supplies current histories and
//! runs their existing code/address/constructor services. No host frame IDs.
use super::super::resources::{self, Ledger, ResourceKey};
use super::{Fragment, Frames, invalid, register_outputs, require};
use crate::programs::evm::{integers, validate};
use crate::{Result, dsl::Program};
use serde_json::{Value, json};
use std::collections::BTreeSet;
#[path = "phase_creation_code.rs"]
pub(super) mod code;
pub(super) fn ram(namespace: u64, owner: u64, index: u64) -> ResourceKey {
    ResourceKey::Memory {
        namespace,
        owner,
        index,
    }
}
pub(super) fn kv(kind: u64, owner: [u64; 3], scope: u64, key: u64) -> ResourceKey {
    ResourceKey::Kv {
        kind,
        owner,
        scope,
        key: [key, 0, 0, 0],
    }
}
pub(super) fn owner(p: &[u64]) -> [u64; 3] {
    [p[13], p[14], p[15] & u64::from(u32::MAX)]
}
pub(super) fn scope(p: &[u64]) -> u64 {
    (p[15] >> 32) | ((p[16] & u64::from(u32::MAX)) << 32)
}
pub(super) fn packet(l: &Ledger, tag: u64, width: usize) -> Result<Vec<u64>> {
    let p = l
        .pending
        .clone()
        .ok_or_else(|| invalid("creation has no owned pending packet"))?;
    require(
        p.len() == width && p[0] == tag && matches!(p[4], 0xf0 | 0xf5),
        "creation owned packet shape/opcode differs",
    )?;
    Ok(p)
}
pub(super) fn get(l: &Ledger, key: ResourceKey) -> Result<Vec<u64>> {
    l.lookup(&key)?
        .ok_or_else(|| invalid(format!("creation lacks actual current resource {key:?}")))
}
pub(super) fn head(l: &Ledger, p: &[u64]) -> Result<Vec<u64>> {
    let h = l
        .owned
        .get(&21)
        .ok_or_else(|| invalid("creation lacks actual journal head21"))?
        .clone();
    require(
        h.len() == 4 && h[..2] == [21, p[1]] && h[2] <= p[3],
        "creation journal frontier differs",
    )?;
    Ok(h)
}
pub(super) fn triple(l: &Ledger, p: &[u64], index: u64) -> Result<u64> {
    let stamp = l.read(8, p[1], index)?[4];
    for ns in 8..=10 {
        let row = l.read(ns, p[1], index)?;
        require(
            row[4] == stamp && stamp < p[3] && row[5..9] == [0; 4],
            "creation needs genuine coupled cleared journal cells",
        )?;
    }
    Ok(stamp)
}
pub(super) fn kernel(
    program: &Program,
    names: &[String],
    name: &str,
    inputs: Vec<u64>,
) -> Result<(Frames, Value, validate::WordMessages)> {
    let ids: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_str() == name)
        .map(|(i, _)| i)
        .collect();
    require(
        names.len() == program.source.components.len() && ids.len() == 1,
        "creation worker missing/ambiguous",
    )?;
    let e = program.run(ids[0] as u32, &inputs, |_, site, context, count| {
        integers::witness_advice(site, context, count)
    })?;
    validate::local_frames(&program.source, &e.frames)?;
    let messages = validate::word_messages(&program.source, &e.frames)?;
    Ok((
        e.frames,
        json!({"replacement_key":null,"operation":{"kind":"kernel","component":name,"inputs":inputs}}),
        messages,
    ))
}
pub(super) fn append(to: &mut Frames, from: Frames) -> Result<()> {
    require(
        to.len() == from.len(),
        "creation component directory differs",
    )?;
    for (to, from) in to.iter_mut().zip(from) {
        to.extend(from);
    }
    Ok(())
}
pub(super) fn merge(to: &mut validate::WordMessages, from: validate::WordMessages) {
    to.receives.extend(from.receives);
    to.sends.extend(from.sends);
}
fn creator_failed(d: &[u64], balance: &[u64], metadata: &[u64], p: &[u64]) -> bool {
    d[5] >= 1024
        || balance[11..15]
            .iter()
            .rev()
            .cmp(p[17..21].iter().rev())
            .is_lt()
        || metadata[11] == u64::MAX
}
pub(super) fn required(l: &Ledger) -> Result<Vec<ResourceKey>> {
    let pending = l
        .pending
        .as_ref()
        .ok_or_else(|| invalid("creation has no pending packet"))?;
    match pending[0] {
        43 => {
            let p = packet(l, 43, 28)?;
            require(p[27] <= 1, "creation source failure is not Boolean")?;
            if p[27] == 1 {
                return Ok(vec![]);
            }
            let o = owner(&p);
            let g = scope(&p);
            let mut keys = BTreeSet::from([ram(4, p[5], 0x104), kv(16, o, g, 0), kv(16, o, g, 2)]);
            if let (Some(d), Some(b), Some(m)) = (
                l.lookup(&ram(4, p[5], 0x104))?,
                l.lookup(&kv(16, o, g, 0))?,
                l.lookup(&kv(16, o, g, 2))?,
            ) {
                if creator_failed(&d, &b, &m, &p) {
                    keys.extend([ram(4, p[5], 0x101), ram(4, p[5], 0x3d)]);
                } else {
                    let h = head(l, &p)?;
                    for ns in 8..=10 {
                        keys.insert(ram(ns, p[1], h[3]));
                    }
                }
            }
            Ok(keys.into_iter().collect())
        }
        45 => {
            let p = packet(l, 45, 29)?;
            let mut keys = vec![];
            if p[26] != 0 {
                let end = p[25]
                    .checked_add(p[26])
                    .ok_or_else(|| invalid("creation initcode source range overflow"))?;
                keys.extend((p[25] / 32..end.div_ceil(32)).map(|index| ram(0, p[5], index)));
            }
            Ok(keys)
        }
        49 => super::phase_lifecycle::required_target(l),
        _ => Err(invalid(
            "creation phase coordinator not installed for this frontier",
        )),
    }
}
pub(super) fn execute(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let tag = l
        .pending
        .as_ref()
        .and_then(|p| p.first())
        .copied()
        .ok_or_else(|| invalid("creation has no owned frontier"))?;
    match tag {
        43 => {
            let p = packet(l, 43, 28)?;
            let (name, args, next) = if p[27] == 1 {
                ("creation_source_abort", p[1..].to_vec(), 2)
            } else {
                require(p[27] == 0, "creation source failure is not Boolean")?;
                let d = l.read(4, p[5], 0x104)?.to_vec();
                let b = get(l, kv(16, owner(&p), scope(&p), 0))?;
                let m = get(l, kv(16, owner(&p), scope(&p), 2))?;
                require(
                    d[5] <= 1024 && d[6..9] == [0; 3] && m[14] <= 1,
                    "creation creator depth/metadata is noncanonical",
                )?;
                let mut args = p[1..].to_vec();
                args.extend([d[5], d[4]]);
                args.extend_from_slice(&b[11..15]);
                args.push(b[10]);
                args.extend_from_slice(&m[11..15]);
                args.push(m[10]);
                if creator_failed(&d, &b, &m, &p) {
                    let desc = l.read(4, p[5], 0x101)?;
                    let size = l.read(4, p[5], 0x3d)?;
                    args.extend_from_slice(&desc[5..9]);
                    args.push(desc[4]);
                    args.extend_from_slice(&size[5..9]);
                    args.push(size[4]);
                    ("creation_creator_soft_failure", args, 2)
                } else {
                    let h = head(l, &p)?;
                    args.push(h[3]);
                    args.extend([0; 12]);
                    args.push(triple(l, &p, h[3])?);
                    args.push(h[2]);
                    ("creation_creator_admit", args, 45)
                }
            };
            let (frames, step, messages) = kernel(program, names, name, args)?;
            let next_packet = resources::frontier(&messages.sends, &messages.receives, next)?;
            l.apply(&messages, name, next)?;
            register_outputs(l, &messages)?;
            Ok(Fragment {
                frames,
                steps: vec![step],
                report: json!({"phase":name}),
                next: next_packet,
                native_receipt: None,
                native_receipt_v2: None,
            })
        }
        45 => load_address(program, names, l),
        49 => super::phase_lifecycle::enter_target(program, names, l),
        _ => Err(invalid(
            "creation phase coordinator not installed for this frontier",
        )),
    }
}
fn address_inputs(program: &Program, names: &[String], request: &[u64]) -> Result<Vec<u64>> {
    require(
        request.len() == 15 && request[0] == 41 && request[3] <= 1,
        "creation address request schema",
    )?;
    let mut creator = [0u8; 20];
    creator[..4].copy_from_slice(&(request[6] as u32).to_be_bytes());
    creator[4..12].copy_from_slice(&request[5].to_be_bytes());
    creator[12..].copy_from_slice(&request[4].to_be_bytes());
    let word_bytes = |limbs: &[u64]| {
        let mut bytes = [0u8; 32];
        for i in 0..4 {
            bytes[24 - 8 * i..32 - 8 * i].copy_from_slice(&limbs[i].to_be_bytes());
        }
        bytes
    };
    let (bytes, mut inputs) = if request[3] == 1 {
        let mut bytes = vec![0xff];
        bytes.extend(creator);
        bytes.extend(word_bytes(&request[7..11]));
        bytes.extend(word_bytes(&request[11..15]));
        (
            bytes,
            request[1..3]
                .iter()
                .chain(&request[4..15])
                .copied()
                .collect::<Vec<_>>(),
        )
    } else {
        require(
            request[8..] == [0; 7],
            "CREATE nonce address request has noncanonical unused parameters",
        )?;
        let nonce = request[7];
        let n = nonce.to_be_bytes();
        let mut rlp = vec![];
        if nonce == 0 {
            rlp.push(0x80);
        } else if nonce < 128 {
            rlp.push(nonce as u8);
        } else {
            let first = n.iter().position(|b| *b != 0).unwrap();
            rlp.push(0x80 + (8 - first) as u8);
            rlp.extend_from_slice(&n[first..]);
        }
        let mut bytes = vec![0xc0 + 21 + rlp.len() as u8, 0x94];
        bytes.extend(creator);
        bytes.extend(rlp);
        (
            bytes,
            vec![
                request[1], request[2], request[4], request[5], request[6], nonce,
            ],
        )
    };
    let mut rate = [0u8; 136];
    rate[..bytes.len()].copy_from_slice(&bytes);
    let mut args = vec![0; 25];
    args.extend(
        rate.chunks_exact(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap())),
    );
    args.push(bytes.len() as u64);
    let id = names
        .iter()
        .position(|n| n == "keccak_final")
        .ok_or_else(|| invalid("creation address needs existing keccak_final"))?;
    let e = program.run(id as u32, &args, |_, _, _, _| {
        Err(invalid("unexpected address hash advice"))
    })?;
    validate::local_frames(&program.source, &e.frames)?;
    require(
        e.outputs.len() == 4,
        "creation address native hash result width",
    )?;
    inputs.extend(e.outputs);
    Ok(inputs)
}
fn load_address(program: &Program, names: &[String], l: &mut Ledger) -> Result<Fragment> {
    let p = packet(l, 45, 29)?;
    let (mut frames, step, messages) =
        kernel(program, names, "creation_code_load_start", p[1..].to_vec())?;
    let waiting = code::packet(&messages.sends, 46)?;
    let request = code::packet(&messages.sends, 36)?;
    let loaded = code::load(program, names, &request, l, &[])?;
    let mut live = messages;
    merge(&mut live, loaded.messages);
    append(&mut frames, loaded.frames)?;
    let create2 = p[4] == 0xf5;
    let mut args = waiting[1..].to_vec();
    args.extend([loaded.ready[3], loaded.ready[4]]);
    if create2 {
        args.extend_from_slice(&loaded.ready[6..10]);
    }
    let (joined, join_step, messages) = kernel(
        program,
        names,
        if create2 {
            "helper_CREATE2_0xF5_code_load_join"
        } else {
            "helper_CREATE_0xF0_code_load_join"
        },
        args,
    )?;
    append(&mut frames, joined)?;
    let waiting = code::packet(&messages.sends, 47)?;
    merge(
        &mut live,
        validate::WordMessages {
            sends: messages.sends.clone(),
            receives: messages.receives.clone(),
        },
    );
    let request = code::packet(&messages.sends, 41)?;
    let (address, address_step, messages) = kernel(
        program,
        names,
        if create2 {
            "helper_CREATE2_0xF5_address"
        } else {
            "helper_CREATE_0xF0_address"
        },
        address_inputs(program, names, &request)?,
    )?;
    append(&mut frames, address)?;
    let target = code::packet(&messages.sends, 42)?;
    merge(&mut live, messages);
    let mut args = waiting[1..].to_vec();
    args.extend_from_slice(&target[3..6]);
    let (joined, last_step, messages) = kernel(program, names, "creation_code_address_join", args)?;
    merge(&mut live, messages);
    append(&mut frames, joined)?;
    let messages = live;
    for row in loaded.initial {
        resources::seed_initial(l, row)?;
    }
    let next = resources::frontier(&messages.sends, &messages.receives, 49)?;
    l.apply(&messages, "creation initcode/address", 49)?;
    register_outputs(l, &messages)?;
    let mut steps = vec![step];
    steps.extend(loaded.steps);
    steps.extend([join_step, address_step, last_step]);
    Ok(Fragment {
        frames,
        steps,
        report: json!({"phase":"creation_code_address","target":target}),
        next,
        native_receipt: None,
        native_receipt_v2: None,
    })
}
