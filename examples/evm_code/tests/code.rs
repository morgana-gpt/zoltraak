use evm::{Coordinator, hints};
use rcs::dsl::build::{BuiltProgram, U, custom::keccak};
use sha3::{Digest, Keccak256};

mod state;

#[path = "../../common/evm.rs"]
mod checks;
use checks::{build as program, generated};

fn digest(bytes: &[u8]) -> [u64; 4] {
    let result = Keccak256::digest(bytes);
    std::array::from_fn(|i| u64::from_be_bytes(result[24 - 8 * i..32 - 8 * i].try_into().unwrap()))
}

fn limbs(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks(8)
        .map(|buf| {
            let mut word = [0; 8];
            word[..buf.len()].copy_from_slice(buf);
            u64::from_le_bytes(word)
        })
        .collect()
}

fn memory(bytes: &[u8], offset: usize) -> (Coordinator, Vec<u64>) {
    let mut s = Coordinator::default();
    hints::begin(&mut s, U::from_words([1]));
    hints::open_frame(
        &mut s,
        1 << 40,
        U::from_words([0; 3]),
        U::from_words([0; 3]),
        U::from_words([0; 4]),
        U::from_words([0; 2]),
    );
    let size = (offset + bytes.len()).div_ceil(32);
    let mut ram = vec![0xa5; size * 32];
    ram[offset..offset + bytes.len()].copy_from_slice(bytes);
    for (i, w) in ram.as_chunks::<32>().0.iter().enumerate() {
        hints::write_scratch(
            &mut s,
            (1 << 21) | i as u32,
            U::from_words([1]),
            U::from_words(limbs(w).try_into().unwrap()),
        );
    }
    (
        s,
        vec![
            (1 << 40) | 2,
            0,
            (size as u64) << 43,
            0,
            offset as u64,
            bytes.len() as u64,
        ],
    )
}

fn write(records: &[witness::Instance]) -> writer::Witness {
    checks::write(records, 1)
}

fn valid(p: &BuiltProgram, w: &writer::Witness) -> bool {
    p.components
        .iter()
        .zip(&w.components)
        .enumerate()
        .all(|(id, (c, r))| {
            id == witness::component_index(witness::id!(keccak))
                || (0..r.count).all(|i| {
                    let start = r.base.witness + i * r.stride.witness;
                    c.satisfies(&w.images.witness[start..][..r.stride.witness])
                })
        })
}

#[test]
fn exact_rate_and_unaligned_memory() {
    generated(check_memory);
}

fn check_memory() {
    let p = program();
    for n in [0, 1, 31, 32, 33, 135, 136, 137, 272] {
        let mut bytes: Vec<u8> = (0..n).map(|i| (13 + 71 * i) as u8).collect();
        if n > 1 {
            bytes[n - 1] = 0;
        }
        let mut args = vec![n as u64];
        args.extend(limbs(&bytes));
        args.resize(37, 0);
        let (records, out) = witness::wg1_at::<4>(
            &mut Coordinator::default(),
            witness::id!(program::advised),
            &args,
        );
        assert_eq!(out, digest(&bytes), "advice n={n}");
        let w = write(&records);
        assert!(valid(&p, &w));
        let k = witness::component_index(witness::id!(keccak));
        assert_eq!(w.components[k].count, n / 136 + 1);
        for offset in [0, 1, 31, 32] {
            let (mut state, args) = memory(&bytes, offset);
            let (records, out) =
                witness::wg1_at::<4>(&mut state, witness::id!(program::ram), &args);
            assert_eq!(out, digest(&bytes), "memory n={n}, offset={offset}");
            let w = write(&records);
            assert_eq!(w.components[k].count, n / 136 + 1);
            assert!(valid(&p, &w));
        }
    }
}

fn records_for_image(
    bytes: &[u8],
    expected: [u64; 4],
    pc: u64,
    dst: [u64; 4],
) -> (Vec<witness::Instance>, Vec<u64>) {
    let mut state = Coordinator::default();
    state.supply_code(expected, bytes.to_vec());
    let mut args = expected.to_vec();
    args.push(pc);
    args.extend(dst);
    let (records, out) = witness::wg1_at::<9>(&mut state, witness::id!(program::image), &args);
    let mut tuple = vec![0];
    tuple.extend(args);
    tuple.extend(out);
    (records, tuple)
}

fn image(bytes: &[u8], expected: [u64; 4], pc: u64, dst: [u64; 4]) -> (writer::Witness, Vec<u64>) {
    let (records, tuple) = records_for_image(bytes, expected, pc, dst);
    (write(&records), tuple)
}

fn push32(bytes: &[u8], pc: usize) -> [u64; 4] {
    let mut result = [0; 32];
    for (x, y) in result.iter_mut().zip(bytes.iter().skip(pc + 1)) {
        *x = *y;
    }
    std::array::from_fn(|i| u64::from_be_bytes(result[24 - 8 * i..32 - 8 * i].try_into().unwrap()))
}

#[test]
fn scan_carries_across_words_and_fetch_obeys_the_seal() {
    generated(check_scan);
}

fn check_scan() {
    let p = program();
    let check = |bytes: &[u8], pc: usize, dst: [u64; 4], jump: bool, ok: bool| {
        let (w, tuple) = image(bytes, digest(bytes), pc as u64, dst);
        assert!(valid(&p, &w));
        let op = bytes.get(pc).copied().unwrap_or(0);
        assert_eq!(
            &tuple[10..15],
            &[1, bytes.len() as u64, op as u64, jump as u64, ok as u64]
        );
        assert_eq!(&tuple[15..], push32(bytes, pc));
        let close = witness::component_index(witness::id!(evm::code::history::close_step));
        assert_eq!(w.components[close].count, 1 + bytes.len().div_ceil(32));
    };
    check(&[], 0, [0; 4], false, false);
    let b = [0x61, 0x5b, 0, 0x5b];
    check(&b, 1, [3, 0, 0, 0], false, true);
    check(&b, 3, [1, 0, 0, 0], true, false);
    check(&b, 3, [3, 0, 0, 1], true, false);
    check(&b, 4, [3 + (1 << 32), 0, 0, 0], false, false);
    check(&b, 200, [200, 0, 0, 0], false, false);
    let mut b = vec![0x5f; 31];
    b.push(0x7f);
    b.extend([0x5b; 33]);
    check(&b, 31, [32, 0, 0, 0], false, false);
    check(&b, 63, [64, 0, 0, 0], false, true);
    check(&b, 64, [63, 0, 0, 0], true, false);
    b.truncate(35);
    check(&b, 31, [34, 0, 0, 0], false, false);
    check(&[0x7f], 0, [0; 4], false, false);
    // Put the first payload byte in lane 31. Every wider payload crosses
    // the boundary. PUSH-looking payload bytes must never restart the skip.
    for n in 1..=32 {
        let mut b = vec![0x5f; 30];
        b.push(0x5f + n);
        b.extend((0..n).map(|i| if i % 2 == 0 { 0x5b } else { 0x7f }));
        b.push(0x5b);
        let after = 31 + u64::from(n);
        check(&b, 30, [31, 0, 0, 0], false, false);
        check(&b, 31, [after, 0, 0, 0], false, true);
    }
    check(
        &[0x5b],
        u32::MAX as usize - 1,
        [u32::MAX.into(), 0, 0, 0],
        false,
        false,
    );
}

#[test]
fn missing_words_read_the_header_and_never_expose_it() {
    generated(check_missing_words);
}

fn check_missing_words() {
    let p = program();
    let reader = witness::component_index(witness::id!(program::image_inner));
    let c = &p.components[reader];
    for len in [0, 1, 31, 32, 33] {
        let bytes = vec![0x5b; len];
        let hash = digest(&bytes);
        // At the final PC, the immediate starts at u32::MAX. Its second
        // word starts at 2^32 and must never wrap back to slot 1.
        for pc in [0, 30, 31, 32, u64::from(u32::MAX) - 1] {
            let (w, tuple) = image(&bytes, hash, pc, [pc, 0, 0, 0]);
            let op = bytes.get(pc as usize).copied().unwrap_or(0);
            let jump = u64::from(op == 0x5b);
            assert_eq!(&tuple[12..15], &[u64::from(op), jump, jump]);
            assert_eq!(&tuple[15..], push32(&bytes, pc as usize));
            assert!(checks::balanced(&p, &w, vec![tuple], vec![]));

            // Skip the initial resolver call. Read back each authenticated
            // slot from the size, fetch, two jump and four PUSH lookups.
            let r = &w.components[reader];
            let values = &w.images.witness[r.base.witness..][..r.stride.witness];
            let slots: Vec<_> = c.permutation[0].tuples[1..]
                .iter()
                .map(|t| c.evaluate(t[2].expression, values)[0])
                .collect();
            let slot = |at: u64| {
                let index = at / 32;
                if index < len.div_ceil(32) as u64 {
                    index + 1
                } else {
                    0
                }
            };
            let here = slot(pc);
            let first = slot(pc + 1);
            let second = slot(pc + 33);
            assert_eq!(
                slots,
                [
                    0, 0, here, 0, here, 0, here, 0, first, second, 0, first, 0, first, second, 0,
                    first, second
                ],
                "len={len}, pc={pc}"
            );
        }
    }
}

#[test]
fn loader_binds_code_to_hash_count_and_zero_padding() {
    generated(check_loader);
}

fn check_loader() {
    let p = program();
    let bytes = [0x5b, 0x60, 0];
    let (w, _) = image(&bytes, digest(&bytes[..2]), 0, [0; 4]);
    assert!(!valid(&p, &w));
    for (word, n, ok) in [
        (0x5b, 1, true),
        (0x005b, 2, true),
        (0x015b, 1, false),
        (0, 0, false),
    ] {
        let args = [(1 << 40) | 2, 0, 0, 0, word, 0, 0, 0, n];
        let (records, ids) = witness::wg1_at::<2>(
            &mut Coordinator::default(),
            witness::id!(program::manual),
            &args,
        );
        assert_eq!(ids, [1, 2]);
        assert_eq!(valid(&p, &write(&records)), ok);
    }
}

#[test]
fn unaligned_memory_images_hash_only_the_requested_slice() {
    let p = program();
    for n in [0, 1, 2, 31, 32, 33, 135, 136, 137, 272] {
        let mut bytes: Vec<u8> = (0..n).map(|i| (i * 71) as u8).collect();
        if n == 2 {
            bytes[0] = 0xef;
        }
        for offset in [0, 1, 31, 32] {
            let (mut state, args) = memory(&bytes, offset);
            let (records, out) =
                witness::wg1_at::<7>(&mut state, witness::id!(program::ram_code), &args);
            assert_eq!(&out[..2], &[1, n as u64]);
            assert_eq!(out[2], u64::from(n == 2));
            assert_eq!(&out[3..], digest(&bytes));
            assert!(valid(&p, &write(&records)));
        }
    }
}

#[test]
fn hash_cost_exact_and_short_with_memory_expansion() {
    let p = program();
    let check = |old: u64, gas: u64, offset: [u64; 4], len: [u64; 4], stage: usize, extent: u64| {
        let mut args = vec![gas, old];
        args.extend(offset);
        args.extend(len);
        let (records, out) = witness::wg1_at::<9>(
            &mut Coordinator::default(),
            witness::id!(program::charge),
            &args,
        );
        assert!(valid(&p, &write(&records)));
        let [short, paid, expanded, words, remaining, ..] = out;
        let actual = if short != 0 {
            0
        } else if paid == 0 {
            1
        } else if expanded == 0 {
            2
        } else {
            3
        };
        assert_eq!(actual, stage);
        if stage == 3 {
            assert_eq!(words, extent);
            assert_eq!(remaining, 0);
            assert_eq!(&out[5..], if len == [0; 4] { [0; 4] } else { offset });
        }
    };
    check(0, 30, [u64::MAX; 4], [0; 4], 3, 0);
    check(0, 29, [u64::MAX; 4], [0; 4], 0, 0);
    let offset = [31, 0, 0, 0];
    let len = [34, 0, 0, 0];
    check(0, 51, offset, len, 3, 3);
    check(0, 50, offset, len, 2, 0);
    check(3, 42, offset, len, 3, 3);
    check(3, 41, offset, len, 1, 0);
    check(0, u32::MAX.into(), offset, [u64::MAX; 4], 1, 0);
    check(0, u32::MAX.into(), [u64::MAX; 4], len, 2, 0);
    check(0, 30 + 23 * 9 + 1, [0; 4], [736, 0, 0, 0], 3, 23);
}

#[test]
fn advice_must_have_the_declared_length_and_canonical_suffix() {
    generated(check_advice);
}

fn check_advice() {
    let p = program();
    for (length, word) in [(0, 1), (1, 0x100), (289, 0)] {
        let mut args = [0; 37];
        args[0] = length;
        args[1] = word;
        let (records, _) = witness::wg1_at::<4>(
            &mut Coordinator::default(),
            witness::id!(program::advised),
            &args,
        );
        assert!(!valid(&p, &write(&records)));
    }
}

#[test]
fn sealed_image_reuse() {
    generated(|| {
        let p = program();
        let id = witness::id!(program::reload);
        for n in [0, 1, 32, 137] {
            let mut state = Coordinator::default();
            let a = vec![0x5b; n];
            let other = vec![0x60; 33];
            let mut args = vec![(1 << 40) | 2, 0, 0, 0];
            for bytes in [a, other] {
                let hash = digest(&bytes);
                state.supply_code(hash, bytes);
                args.extend(hash);
            }
            let (rows, out) = witness::wg1_at::<4>(&mut state, id, &args);
            assert_eq!(out, [1, 2, 1, n as u64]);
            let seal = witness::component_index(witness::id!(evm::code::seal));
            assert_eq!(rows.iter().filter(|r| r.component == seal).count(), 2);
            state::checked_call(&p, &rows, id, &args, &out);
        }
    });
}

#[test]
fn cannot_read_before_sealing() {
    generated(check_seal_order);
}

fn check_seal_order() {
    // Move the previous timestamp to the future in the first seal lookup.
    // Recompute all carries and dependent values with WG2.
    let p = program();
    let bytes = [0x5b];
    let (mut records, _) = records_for_image(&bytes, digest(&bytes), 0, [0; 4]);
    let reader = witness::component_index(witness::id!(program::image_inner));
    let r = records.iter_mut().find(|r| r.component == reader).unwrap();
    let mut a = r.advice().to_vec();
    // The first access follows the load's image ID, length and clocked reply.
    assert_eq!(a[3], (1 << 40) | 6);
    a[3] = (1 << 40) | 8;
    *r = witness::Instance::new(r.component, r.inputs(), &a);
    assert!(!valid(&p, &write(&records)));
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_published_words_flags_and_logical_length() {
    generated(check_image_proof);
}

#[cfg(feature = "proof")]
fn check_image_proof() {
    use rcs::{
        Protocol, Statement,
        protocol::{Profile, Wg2, pack_wg2},
    };
    let p = program();
    let key = Protocol::vspark(&p, Profile::default()).unwrap();
    let mut bytes = vec![0x5f; 137];
    bytes[31] = 0x61;
    bytes[32] = 0x5b;
    bytes[34] = 0x5b;
    bytes[136] = 0;
    let (mut records, tuple) = records_for_image(&bytes, digest(&bytes), 31, [34, 0, 0, 0]);
    let w = write(&records);
    let mut st = Statement {
        counts: w.components.iter().map(|r| r.count as u32).collect(),
        left: vec![tuple],
        right: vec![],
        log_inv_rate: 1,
    };
    let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let proof = key
        .prove_wg2(
            &st,
            &h,
            words,
            Wg2 {
                components: &w.components,
                images: &w.images,
                tuple_bits: &writer::TUPLE_BITS,
            },
        )
        .unwrap();
    key.verify(&st, &h, &proof).unwrap();
    for i in [1, 11, 12, 13, 14, 15] {
        st.left[0][i] ^= 1;
        assert!(key.verify(&st, &h, &proof).is_err());
        st.left[0][i] ^= 1;
    }
    // Alter only the terminal record. WG2 regenerates locally consistent
    // rows. The permutation must still reject each altered history.
    let closer = witness::component_index(witness::id!(evm::code::history::close_step));
    for (slot, field) in [(2, 1), (2, 5), (0, 5)] {
        let i = records
            .iter()
            .position(|r| r.component == closer && r.inputs() == [1, slot])
            .unwrap();
        let r = &records[i];
        let mut advice = r.advice().to_vec();
        assert_eq!(advice.len(), 6); // time, four data limbs, length or jump mask
        advice[field] ^= 1;
        let altered = witness::Instance::new(closer, r.inputs(), &advice);
        let original = std::mem::replace(&mut records[i], altered);
        let w = write(&records);
        assert!(valid(&p, &w));
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        assert!(
            key.prove(&st, &h, &words)
                .and_then(|proof| key.verify(&st, &h, &proof))
                .is_err(),
            "slot {slot}, field {field}"
        );
        records[i] = original;
    }
}

#[test]
fn call_address_gas_and_frame_rules() {
    let p = program();
    let active = (1..=17).map(|i| ([i, 0, 0], 320 + i));
    for (addr, handler) in active.chain([
        ([256, 0, 0], 338),
        ([0, 0, 0], 0),
        ([18, 0, 0], 0),
        ([257, 0, 0], 0),
        ([4, 0, 1], 0),
        ([77, 0, 0], 0),
    ]) {
        for (gas, request, value, depth, balance, can) in [
            (64, [u64::MAX; 4], 7, 1022, 7, true),
            (6400, [0, 1, 0, 0], 7, 1023, 7, false),
            (7000, [3, 0, 0, 0], 7, 0, 6, false),
            (63, [60, 0, 0, 0], 0, 0, 0, true),
        ] {
            let mut args = addr.to_vec();
            args.extend([handler, gas]);
            args.extend(request);
            let pays = u64::from(value != 0);
            let read_only = u64::from(gas != 63);
            args.extend([pays, depth, balance, 0, 0, 0, value, 0, 0, 0, read_only]);
            let (rows, out) = witness::wg1_at::<45>(
                &mut Coordinator::default(),
                witness::id!(program::call_checks),
                &args,
            );
            state::checked_call(&p, &rows, witness::id!(program::call_checks), &args, &out);
            let cap = gas - gas / 64;
            let debit = if request[1] != 0 {
                cap
            } else {
                cap.min(request[0])
            };
            assert_eq!(
                &out[..5],
                [
                    u64::from(handler != 0),
                    handler,
                    debit,
                    debit + 2300 * pays,
                    can as u64
                ]
            );
            for (fields, (account, caller, amount, flag)) in
                out[5..].as_chunks::<10>().0.iter().zip([
                    (addr, 77, value, read_only),
                    ([77, 0, 0], 77, value, read_only),
                    ([77, 0, 0], 78, 79, read_only),
                    (addr, 77, 0, 1),
                ])
            {
                assert_eq!(fields[0], account[0]);
                assert_eq!(fields[1], account[1]);
                assert_eq!(fields[2], account[2] | caller << 32);
                assert_eq!(&fields[5..], [amount, 0, 0, 0, flag]);
            }
            args[3] ^= 1;
            let (rows, _) = witness::wg1_at::<45>(
                &mut Coordinator::default(),
                witness::id!(program::call_checks),
                &args,
            );
            assert!(!valid(&p, &write(&rows)));
        }
    }
}

#[test]
fn exact_delegation_prefix_and_address_order() {
    let p = program();
    let mut code = vec![0xef, 1, 0];
    code.extend([0; 19]);
    code.push(4);
    for (n, tag) in [(23, 0xef), (22, 0xef), (24, 0xef), (23, 0xee)] {
        let mut payload = code.clone();
        payload.resize(n, 0);
        payload[0] = tag;
        let mut s = Coordinator::default();
        let mut args = vec![1 << 40, 0, 0, 0];
        args.extend(digest(&payload));
        s.supply_code(digest(&payload), payload);
        let (rows, out) = witness::wg1_at::<4>(&mut s, witness::id!(program::designation), &args);
        assert_eq!(out[0], (n == 23 && tag == 0xef) as u64);
        if out[0] == 1 {
            assert_eq!(out[1..], [4, 0, 0]);
        }
        state::checked_call(&p, &rows, witness::id!(program::designation), &args, &out);
    }
}

#[test]
fn creation_addresses_eligibility_and_deposit_limit() {
    generated(check_creation);
}

fn check_creation() {
    let p = program();
    let low160 = |bytes: &[u8]| {
        let [x, y, z, _] = digest(bytes);
        [x, y, z & 0xffff_ffff]
    };
    let owner = [0x1122334455667788u64, 0x0102030405060708, 0xf0f1f2f3];
    let network = |limbs: &[u64]| {
        limbs
            .iter()
            .rev()
            .flat_map(|x| x.to_be_bytes())
            .collect::<Vec<_>>()
    };
    let address = &network(&owner)[4..];
    let init = digest(&[]);
    let salt = [1, 0, 0, 0xaabbccdd11223344];
    let salted = low160(&[&[255][..], address, &network(&salt), &network(&init)].concat());
    for (nonce, depth, value, len, dest_nonce, has_code) in [
        (0u64, 0, 7, 0, 0, false),
        (1, 0, 7, 24576, 0, false),
        (127, 0, 7, 24577, 0, true),
        (128, 1023, 7, 1, 0, false),
        (256, 0, 8, 49, 1, false),
        (u64::MAX - 1, 1022, 6, 32, 0, false),
        (u64::MAX, 0, 0, 0, 0, false),
    ] {
        let bytes = nonce.to_be_bytes();
        let raw = &bytes[nonce.leading_zeros() as usize / 8..];
        let scalar = match nonce {
            0 => vec![0x80],
            1..=127 => raw.to_vec(),
            _ => [&[0x80 + raw.len() as u8][..], raw].concat(),
        };
        let data = [
            &[0xc0 + 21 + scalar.len() as u8, 0x94][..],
            address,
            &scalar,
        ]
        .concat();
        let mut args = owner.to_vec();
        args.push(nonce);
        args.extend(salt);
        args.extend(init);
        args.extend([
            depth, 7, 0, 0, 0, value, 0, 0, 0, len, 0, 0, 0, 1, dest_nonce,
        ]);
        args.extend(if has_code { digest(&[0]) } else { digest(&[]) });
        let (rows, out) = witness::wg1_at::<10>(
            &mut Coordinator::default(),
            witness::id!(program::creation),
            &args,
        );
        assert_eq!(&out[..3], low160(&data), "CREATE nonce {nonce}");
        assert_eq!(&out[3..6], salted);
        assert_eq!(
            out[6],
            u64::from(depth < 1023 && value <= 7 && nonce != u64::MAX)
        );
        assert_eq!(out[7], 200 * len);
        assert_eq!(out[8], u64::from(len > 24576));
        assert_eq!(out[9], u64::from(dest_nonce == 0 && !has_code));
        state::checked_call(&p, &rows, witness::id!(program::creation), &args, &out);
    }
}
