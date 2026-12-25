use evm::{Coordinator, hints};
use rcs::dsl::build::{BuiltProgram, Program, U, custom::keccak};
use sha3::{Digest, Keccak256};

mod state;

// Debug builds of the generated WG1/WG2 kernels keep large byte buffers on the stack.
fn generated(test: fn()) {
    std::thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

fn program() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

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
    writer::write(writer::allocate(
        records,
        1,
        &writer::BalancedStaticScheduler,
    ))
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
    state.supply_code(bytes.to_vec());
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
fn loader_binds_code_to_hash_count_and_zero_padding() {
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
    for n in [0, 1, 31, 32, 33, 135, 136, 137, 272] {
        let bytes: Vec<u8> = (0..n).map(|i| (i * 71) as u8).collect();
        for offset in [0, 1, 31, 32] {
            let (mut state, args) = memory(&bytes, offset);
            let (records, out) =
                witness::wg1_at::<6>(&mut state, witness::id!(program::ram_code), &args);
            assert_eq!(&out[..2], &[1, n as u64]);
            assert_eq!(&out[2..], digest(&bytes));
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
fn cannot_read_before_sealing() {
    // Move the previous timestamp to the future in the first seal lookup.
    // Recompute all carries and dependent values with WG2.
    let p = program();
    let bytes = [0x5b];
    let (mut records, _) = records_for_image(&bytes, digest(&bytes), 0, [0; 4]);
    let reader = witness::component_index(witness::id!(program::image_inner));
    let r = records.iter_mut().find(|r| r.component == reader).unwrap();
    let mut a = r.advice().to_vec();
    // The first access follows the load's image ID, length and clocked reply.
    assert_eq!(a[7], (1 << 40) | 5);
    a[7] = (1 << 40) | 7;
    *r = witness::Instance::new(r.component, r.inputs(), &a);
    assert!(!valid(&p, &write(&records)));
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_published_words_flags_and_logical_length() {
    use rcs::{
        Statement, Verifier,
        verifier::{Profile, Wg2, pack_wg2},
    };
    let p = program();
    let key = Verifier::vspark(&p, Profile::default()).unwrap();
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
