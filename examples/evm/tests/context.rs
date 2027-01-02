use evm::{Coordinator, Evm, workers};
use rcs::{
    Statement,
    dsl::build::{BuiltProgram, Program, U, custom::keccak},
};
use witness::{Instance, component_index};
#[path = "../../common/evm.rs"]
mod checks;
use checks::{balanced, build, slot};

// With a single worker the generated controller runs on the calling thread.
fn write(records: &[Instance], threads: usize) -> writer::Witness {
    checks::generated(|| checks::write(records, threads))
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

fn valid(built: &BuiltProgram, result: &writer::Witness, inputs: [u64; 3]) -> bool {
    let public = statement(result, inputs);
    balanced(built, result, public.left, public.right)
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
    let built = build();
    let count = |id: usize| {
        let paths = built.paths(component_index(id));
        records
            .iter()
            .filter(|r| paths.contains(&r.component))
            .count()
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
    assert!(valid(&built, &result, program::PUBLIC_INPUTS));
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
    // Only the shared continuation must have one relation. Other entries
    // can have several DAG paths behind their dispatch IDs.
    assert_eq!(built.paths(index), &[index]);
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
        let paths = built.paths(component_index(id));
        let n = records
            .iter()
            .position(|r| paths.contains(&r.component))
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
        Protocol,
        protocol::{Profile, pack_wg2},
    };
    let built = build();
    let key = Protocol::vspark(&built, Profile::default()).unwrap();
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
        (witness::id!(program::recreate), 0),
        (witness::id!(program::recreate), 1),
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
    checks::generated(check_creation_and_reset);
}

fn check_creation_and_reset() {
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

#[test]
fn warmth_refunds_and_root_settlement() {
    let p = build();
    let id = witness::id!(program::slot_refunds);
    let run = |delta: i32, floor: u32| {
        let arg = u64::from(delta as u32) | (u64::from(floor) << 32);
        let (records, [gas]) = witness::wg1_at::<1>(&mut Coordinator::default(), id, &[arg]);
        let mut call = entry(id, arg);
        call[2] |= gas << 8;
        (records, call, gas)
    };
    // The second transaction spent 21,004 gas, so at most 4,200 is refunded.
    for (delta, floor, expected) in [
        (0, 21_000, 78_996),
        (1_000, 21_000, 79_000),
        (4_199, 0, 83_195),
        (4_800, 0, 83_196),
        (i32::MAX, 0, 83_196),
        (4_800, 25_000, 75_000),
    ] {
        let (records, call, gas) = run(delta, floor);
        assert_eq!(gas, expected);
        assert!(balanced(&p, &write(&records, 1), vec![call], vec![]));
    }
    for (delta, floor) in [(-1, 0), (i32::MIN, 0), (0, 100_001)] {
        let (records, call, _) = run(delta, floor);
        assert!(!balanced(&p, &write(&records, 1), vec![call], vec![]));
    }
    // Forge the saved warmth bit or refund amount in an actual undo row.
    let (mut records, call, _) = run(4_800, 0);
    let restore = component_index(witness::id!(workers::restore_slot));
    for kind in [4u64, 5] {
        let i = records
            .iter()
            .position(|r| r.component == restore && r.inputs()[4] == ((kind << 24) | 1))
            .unwrap();
        records[i].inputs_mut()[12] ^= 1;
        assert!(!balanced(
            &p,
            &write(&records, 1),
            vec![call.clone()],
            vec![]
        ));
        records[i].inputs_mut()[12] ^= 1;
    }
}

#[test]
fn selfdestruct_and_recreation_share_no_stale_storage() {
    checks::generated(check_recreation);
}

fn check_recreation() {
    let p = build();
    let id = witness::id!(program::recreate);
    let deleted = component_index(witness::id!(workers::release_deletion));
    let fresh = p.paths(component_index(witness::id!(workers::release_fresh)));
    let ordinary = component_index(witness::id!(workers::release_slot));
    for (revert, contents) in [(0, [123, 0]), (1, [71, 42])] {
        let mut state = Coordinator::default();
        let (mut records, []) = witness::wg1_at::<0>(&mut state, id, &[revert]);
        let valid = |records: &[Instance]| {
            balanced(&p, &write(records, 2), vec![entry(id, revert)], vec![])
        };
        assert!(valid(&records));
        for (i, value) in contents.into_iter().enumerate() {
            assert_eq!(
                state.storage(U::from_words([33, 0, 0]), [i as u64, 0, 0, 0]),
                Some([value, 0, 0, 0])
            );
        }
        let deletion = records.iter().position(|r| r.component == deleted);
        assert_eq!(deletion.is_some(), revert == 0);
        if let Some(row) = deletion {
            let first = records
                .iter()
                .position(|r| fresh.contains(&r.component) && r.inputs()[16] == 1)
                .unwrap();
            for i in [row, first] {
                // The generic worker sees exactly this common prefix. Even
                // when the journal head is right, the domain must forbid it.
                let fake = Instance::new(ordinary, &records[i].inputs()[..15], &[]);
                let original = std::mem::replace(&mut records[i], fake);
                let w = write(&records, 2);
                let layout = &w.components[ordinary];
                let pos = records[..i]
                    .iter()
                    .filter(|r| r.component == ordinary)
                    .count();
                let start = layout.base.witness + pos * layout.stride.witness;
                let words = &w.images.witness[start..][..layout.stride.witness];
                assert!(!p.components[ordinary].satisfies(words));
                records[i] = original;
            }
            for (i, field) in [(row, 16), (first, 16), (first, 18)] {
                records[i].inputs_mut()[field] ^= 1;
                assert!(!valid(&records));
                records[i].inputs_mut()[field] ^= 1;
            }
        }
    }
}
