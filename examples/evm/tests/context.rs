use evm::{Coordinator, Evm, workers};
use rcs::{
    Statement,
    dsl::build::{
        BuiltProgram, CustomComponent, Program, U,
        custom::{evaluate_keccak, keccak},
    },
};
use witness::{Instance, component_index};

fn build() -> BuiltProgram {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    built
}

fn write(records: &[Instance], threads: usize) -> writer::Witness {
    writer::write(writer::allocate(
        records,
        threads,
        &writer::BalancedStaticScheduler,
    ))
}

fn statement(result: &writer::Witness, [gas, extent, flag]: [u64; 3]) -> Statement {
    let target = witness::id!(program::root) as u128;
    let payload = gas | extent << 32 | flag << 53;
    let entry = Evm::CALL_TAG as u128 | target << 8 | (payload as u128) << 72;
    Statement {
        counts: result.components.iter().map(|c| c.count as u32).collect(),
        left: vec![vec![entry as u64, (entry >> 64) as u64]],
        right: vec![],
        log_inv_rate: 1,
    }
}

// The WG2 side is bit-tight, including between tuples. Extract exactly one
// tuple even when both ends share words with neighboring slots.
fn slot(image: &[u64], start: usize, bits: usize) -> Vec<u64> {
    let mut words = vec![0; bits.div_ceil(64)];
    for i in 0..bits {
        let pos = start + i;
        words[i / 64] |= ((image[pos / 64] >> (pos % 64)) & 1) << (i % 64);
    }
    words
}

fn valid(built: &BuiltProgram, result: &writer::Witness, inputs: [u64; 3]) -> bool {
    let public = statement(result, inputs);
    balanced(built, result, public.left, public.right)
}

fn balanced(
    built: &BuiltProgram,
    result: &writer::Witness,
    left: Vec<Vec<u64>>,
    right: Vec<Vec<u64>>,
) -> bool {
    let mut sides = [left, right];
    for (id, range) in result.components.iter().enumerate() {
        let component = &built.components[id];
        for i in 0..range.count {
            let start = range.base.witness + i * range.stride.witness;
            let w = &result.images.witness[start..start + range.stride.witness];
            if component.custom() == Some(CustomComponent::Keccak) {
                let (output, input) = w.split_at(25);
                let expected = evaluate_keccak(&mut (), U::from_words(input.try_into().unwrap()));
                if expected.words() != output {
                    return false;
                }
                sides[1].push([&[0, id as u64][..], input, output].concat());
                continue;
            }
            if !component.satisfies(w) {
                return false;
            }
            for (side, tuples) in sides.iter_mut().enumerate() {
                let data = result.permutation_instance(id, i, side);
                let mut offset = 0;
                for &bits in writer::TUPLE_BITS[id][side] {
                    tuples.push(slot(data, offset, bits));
                    offset += bits;
                }
            }
        }
    }
    // Removing high zero words is equivalent to extending both sides to
    // the same width. Keep multiplicities, including all-zero tuples.
    for side in &mut sides {
        for tuple in &mut *side {
            while tuple.last() == Some(&0) {
                tuple.pop();
            }
        }
        side.sort_unstable();
    }
    sides[0] == sides[1]
}

#[test]
fn unaligned_tuple_stops_at_the_next_slot() {
    assert_eq!(slot(&[u64::MAX, u64::MAX], 61, 7), [0x7f]);
    assert_eq!(slot(&[1 << 63, 5], 63, 65), [11, 0]);
}

#[test]
fn nested_revert_sibling_reuse_and_transaction_boundary() {
    let mut coordinator = Coordinator::default();
    let (records, []) = witness::wg1(&mut coordinator, &program::Target::inputs());
    assert_eq!(
        coordinator.storage(U::from_words([12, 3, 1]), [0; 4]),
        Some([17, 0, 0, 0])
    );
    let count = |id: usize| {
        let index = component_index(id);
        records.iter().filter(|r| r.component == index).count()
    };
    assert_eq!(count(witness::id!(program::echo)), 2);
    assert_eq!(count(witness::id!(keccak)), 1);
    assert_ne!(component_index(witness::id!(keccak)), witness::id!(keccak));
    assert_eq!(count(witness::id!(workers::restore_slot)), 11);
    assert_eq!(count(witness::id!(workers::release_slot)), 7);
    assert_eq!(count(witness::id!(workers::close_scratch)), 14);
    assert_eq!(count(witness::id!(workers::copy_chunk)), 7);
    assert_eq!(count(witness::id!(workers::close_transient)), 6);
    let result = write(&records, 1);
    assert_eq!(result.images, write(&records, 4).images);
    assert!(valid(&build(), &result, program::PUBLIC_INPUTS));
}

#[test]
fn suspended_destination_and_return_policy_are_authenticated() {
    let built = build();
    let (mut records, []) = witness::generate();
    let root = component_index(witness::id!(program::root));
    let pos = records.iter().position(|r| r.component == root).unwrap();
    let mut advice = records[pos].advice().to_vec();
    // The outer CALL in tx 1 requests two bytes at offset two.
    let saved = 2 | (2 << 26) | (1 << 52);
    let index = advice.iter().position(|&v| v == saved).unwrap();
    for forged in [
        saved ^ 1,
        saved ^ (1 << 26),
        saved ^ (1 << 52),
        saved ^ (3 << 52),
    ] {
        advice[index] = forged;
        records[pos] = Instance::new(root, records[pos].inputs(), &advice);
        let result = write(&records, 1);
        assert!(!valid(&built, &result, program::PUBLIC_INPUTS));
        if forged >> 52 != 1 {
            let r = &result.components[root];
            let row = &result.images.witness[r.base.witness..][..r.stride.witness];
            assert!(!built.components[root].satisfies(row));
        }
    }
}

#[test]
fn catalog_constraints_require_consecutive_images_and_words() {
    let built = build();
    let (mut records, []) = witness::generate();
    let root = component_index(witness::id!(program::root));
    let pos = records.iter().position(|r| r.component == root).unwrap();
    let (a, b, c) = (1_u64 << 32, 2_u64 << 32, 3_u64 << 32);
    // Bypass native checks and inspect the root alone. This isolates the
    // catalogue constraints from the fixed code reads and closures.
    for (keys, expected) in [
        ([a, a + 1, b], true),
        ([a, b, c], true),
        ([a, a + 1, a + 2], true),
        ([0, a, b], false),
        ([b, b + 1, c], false),
        ([a + 1, a + 2, b], false),
        ([a, a, b], false),
        ([a, a + 2, b], false),
        ([a, a + 1, c], false),
        ([a, b + 1, c], false),
        ([a, b, a + 1], false),
    ] {
        records[pos].inputs_mut()[3..].copy_from_slice(&keys);
        let result = write(&records, 1);
        let range = &result.components[root];
        let row = &result.images.witness[range.base.witness..][..range.stride.witness];
        assert_eq!(built.components[root].satisfies(row), expected, "{keys:?}");
    }
}

#[test]
fn shared_continuation_accepts_exactly_its_ids_and_receipts_preserve_them() {
    let built = build();
    let (mut records, []) = witness::generate();
    let index = component_index(witness::id!(program::resume));
    assert_eq!(built.components.len(), program::COMPONENTS.len());
    assert_eq!(built.component_ids(index).primary(), 8);
    assert_ne!(index, 8);
    let pos = records.iter().position(|r| r.component == index).unwrap();
    let original = records[pos].inputs()[3];
    assert_eq!((original >> 50) & 0xff, 63);
    let component = &built.components[index];
    let right = &component.permutation[1];
    for opcode in 0..=255_u64 {
        records[pos].inputs_mut()[3] = (original & !(0xff << 50)) | (opcode << 50);
        let result = write(&records, 1);
        let range = &result.components[index];
        let row = &result.images.witness[range.base.witness..][..range.stride.witness];
        let assigned = matches!(opcode, 8..=11 | 63 | 250..=255);
        assert_eq!(component.satisfies(row), assigned, "opcode {opcode}");
        if assigned {
            assert_eq!(component_index(opcode as usize), index);
            let data = result.permutation_instance(index, 0, 1);
            let receipt = right
                .tuples
                .iter()
                .find(|tuple| {
                    right.layout.read(data, tuple[0].location) == [u64::from(Evm::CALL_TAG)]
                })
                .unwrap();
            assert_eq!(right.layout.read(data, receipt[1].location), [opcode]);
            // Only the original instance matches the actual caller's transfer.
            assert_eq!(valid(&built, &result, program::PUBLIC_INPUTS), opcode == 63);
        }
    }
}

#[test]
fn passive_checks_can_be_replayed_in_reverse_order() {
    let (mut records, []) = witness::generate();
    let root = component_index(witness::id!(program::root));
    let resume = component_index(witness::id!(program::resume));
    let echo = component_index(witness::id!(program::echo));
    let permutation = component_index(witness::id!(keccak));
    let passive = |index| ![root, resume, echo, permutation].contains(&index);
    let positions: Vec<_> = records
        .iter()
        .enumerate()
        .filter_map(|(i, row)| passive(row.component).then_some(i))
        .collect();
    assert!(positions.len() > 1);
    for i in 0..positions.len() / 2 {
        records.swap(positions[i], positions[positions.len() - 1 - i]);
    }
    assert!(valid(&build(), &write(&records, 4), program::PUBLIC_INPUTS));
}

#[test]
fn a_false_undo_or_a_missing_boundary_cannot_balance() {
    let built = build();
    let (mut records, []) = witness::generate();
    for (id, index) in [
        (witness::id!(workers::restore_slot), 2),    // journal head
        (witness::id!(workers::restore_slot), 12),   // old value
        (witness::id!(workers::restore_slot), 16),   // prior timestamp
        (witness::id!(workers::release_slot), 1),    // previous write
        (witness::id!(workers::close_transient), 8), // account
        (witness::id!(workers::close_scratch), 3),   // final timestamp
        (witness::id!(workers::copy_chunk), 3),      // child birth
        (witness::id!(workers::copy_chunk), 5),      // destination
        (witness::id!(workers::copy_chunk), 6),      // byte count
        (witness::id!(workers::copy_chunk), 8),      // source word
        (witness::id!(workers::copy_chunk), 13),     // prior destination word
        (witness::id!(keccak), 0),                   // backend input
        (witness::id!(program::resume), 1),          // parent code location
    ] {
        let n = records
            .iter()
            .position(|r| r.component == component_index(id))
            .unwrap();
        records[n].inputs_mut()[index] ^= 1;
        assert!(
            !valid(&built, &write(&records, 1), program::PUBLIC_INPUTS),
            "component {id}, word {index}"
        );
        records[n].inputs_mut()[index] ^= 1;
    }
    records.pop();
    assert!(!valid(&built, &write(&records, 1), program::PUBLIC_INPUTS));
}

fn run(inputs: [u64; 3]) -> writer::Witness {
    let (records, []) = witness::wg1(
        &mut Coordinator::default(),
        &program::Target::with_catalog(inputs),
    );
    write(&records, 1)
}

#[test]
fn gas_extent_and_permission_constraints() {
    let built = build();
    let root = component_index(witness::id!(program::root));
    let accepts = |args| {
        let result = run(args);
        let range = &result.components[root];
        let w = &result.images.witness[range.base.witness..][..range.stride.witness];
        built.components[root].satisfies(w)
    };
    // C(1_482_142) = 4_294_963_824. One more word is beyond u32.
    let limit = [u32::MAX.into(), 1_482_142, 0];
    assert!(accepts(limit));
    let result = run(limit);
    assert!(valid(&built, &result, limit));
    assert!(!valid(&built, &result, program::PUBLIC_INPUTS));
    assert!(!accepts([limit[0], limit[1] + 1, 0]));
    assert!(!accepts([limit[0], (1 << 21) - 1, 0]));
    assert!(!accepts([3_474, 0, 0])); // no paid word for the store
    assert!(!accepts([3_474, 1, 1])); // static writes and dropping static permission
    assert!(!accepts([2_002, 1, 0])); // cannot forward 2,000 after expansion
}

#[test]
#[cfg(feature = "proof")]
fn verify_with_v_spark() {
    use rcs::{
        Verifier,
        verifier::{Profile, pack_wg2},
    };
    let built = build();
    let key = Verifier::vspark(&built, Profile::default()).unwrap();
    let prove = |result: &writer::Witness, mut st: Statement| {
        let (h, w) = pack_wg2(key.program(), &result.components, &result.images.witness).unwrap();
        let proof = key.prove_owned(&st, &h, w).unwrap();
        key.verify(&st, &h, &proof).unwrap();
        eprintln!("verified {} proof bytes", proof.len());
        st.left[0][1] ^= 1 << 8; // different public input
        assert!(key.verify(&st, &h, &proof).is_err());
    };
    for args in [program::PUBLIC_INPUTS, [u32::MAX.into(), 1_482_142, 0]] {
        let result = run(args);
        assert!(valid(&built, &result, args));
        prove(&result, statement(&result, args));
    }
    for (id, arg) in [
        (witness::id!(program::message), u64::MAX),
        (witness::id!(program::deploy), 0),
    ] {
        let (records, _) = witness::wg1_at::<0>(&mut Coordinator::default(), id, &[arg]);
        let result = write(&records, 2);
        let st = Statement {
            counts: result.components.iter().map(|c| c.count as u32).collect(),
            left: vec![entry(id, arg)],
            right: vec![],
            log_inv_rate: 1,
        };
        prove(&result, st);
    }
}

#[test]
fn malformed_hot_counters_fail_inside_the_receiving_component() {
    let built = build();
    let (mut records, []) = witness::generate();
    let id = component_index(witness::id!(program::resume));
    let pos = records.iter().position(|r| r.component == id).unwrap();
    let original = records[pos].inputs().to_vec();
    assert_eq!(original.len(), 4);
    let mut invalid = |i: usize, mask: u64, bits: u64| {
        records[pos].inputs_mut()[i] = (original[i] & !mask) | bits;
        let result = write(&records, 1);
        let range = &result.components[id];
        let row = &result.images.witness[range.base.witness..][..range.stride.witness];
        assert!(!built.components[id].satisfies(row));
        records[pos].inputs_mut()[i] = original[i];
    };
    let step = (1 << 40) - 1;
    invalid(0, step, step); // clock must not spill into the transaction prefix
    invalid(2, 0x7ff << 32, 0); // peek on empty stack
    invalid(2, 0x7ff << 32, 1024 << 32); // push on full stack
    invalid(3, 0x3ff << 40, 1023 << 40); // call at maximum depth
}

#[test]
fn undo_cannot_cross_the_mark_or_restore_an_old_timestamp() {
    let built = build();
    let (mut records, []) = witness::generate();
    let id = component_index(witness::id!(workers::restore_slot));
    let pos = records.iter().position(|r| r.component == id).unwrap();
    let undo = records[pos].inputs().to_vec();
    for (field, replacement) in [(1, undo[2]), (3, undo[2]), (16, undo[0] + 1)] {
        records[pos].inputs_mut()[field] = replacement;
        let result = write(&records, 1);
        let range = &result.components[id];
        let row = &result.images.witness[range.base.witness..][..range.stride.witness];
        assert!(!built.components[id].satisfies(row));
        records[pos].inputs_mut()[field] = undo[field];
    }
}

fn entry(id: usize, arg: u64) -> Vec<u64> {
    vec![(id as u64) << 8 | Evm::CALL_TAG as u64, arg << 8, arg >> 56]
}

#[test]
fn journaled_message_and_short_output_window() {
    let p = build();
    let id = witness::id!(program::message);
    for request in [0, 1, 50_000, u64::MAX] {
        let (records, _) = witness::wg1_at::<0>(&mut Coordinator::default(), id, &[request]);
        let result = write(&records, 2);
        assert!(balanced(&p, &result, vec![entry(id, request)], vec![]));
    }
}

#[test]
fn creation_and_reset_rollback() {
    let p = build();
    let id = witness::id!(program::deploy);
    let mut state = Coordinator::default();
    let (mut records, _) = witness::wg1_at::<0>(&mut state, id, &[0]);
    let result = write(&records, 2);
    assert!(balanced(&p, &result, vec![entry(id, 0)], vec![]));
    assert_eq!(
        state.storage(U::from_words([33, 0, 0]), [0; 4]),
        Some([11, 0, 0, 0])
    );
    // Changing the restored marker must break the account history.
    let undo = component_index(witness::id!(workers::restore_slot));
    let row = records
        .iter_mut()
        .find(|r| r.component == undo && r.inputs()[4] == 1 << 24 && r.inputs()[8] == 4)
        .unwrap();
    row.inputs_mut()[12] ^= 1;
    assert!(!balanced(
        &p,
        &write(&records, 2),
        vec![entry(id, 0)],
        vec![]
    ));
}
