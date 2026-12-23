#[path = "../harness.rs"]
mod harness;
#[cfg(feature = "no-alloc")]
#[path = "../../common/no_alloc.rs"]
mod no_alloc;
use program::{M, N, Target};
use rcs::dsl::build::Program;

fn native(inputs: [u64; M]) -> harness::Trace<M> {
    program::reference::generate::<
        { witness::id!(program::root) },
        { witness::id!(program::worker_a) },
        { witness::id!(program::worker_b) },
    >(inputs)
}
fn generated(inputs: [u64; M]) -> harness::Trace<M> {
    let mut state = program::State::default();
    let (records, outputs) = witness::wg1(&mut state, &inputs);
    (witness::FrozenRecords::new(state, records), outputs)
}

#[test]
fn alternating_exchange_matches_every_native_record_and_permutation_tuple() {
    for threads in [1, 4] {
        harness::validate(Target::inputs(), native, generated, threads);
    }
    let (records, outputs) = generated(Target::inputs());
    assert_eq!(records.len(), 3); // Launcher, A, B; no delegated C.
    assert_eq!(records[1].component, witness::id!(program::worker_a));
    assert_eq!(records[2].component, witness::id!(program::worker_b));
    for r in &records[1..] {
        assert_eq!(r.advice().len(), N);
    }
    let expected = native(Target::inputs()).0;
    assert!(records.state().packets().eq(expected.state().packets()));
    assert_eq!(records.state().packets().last().unwrap(), &outputs);
}

fn packets(payloads: &[u64], domain: u64, first_channel: usize) -> Vec<u64> {
    let mut tuples = Vec::new();
    for (i, payload) in payloads.chunks_exact(M).enumerate() {
        tuples.extend([
            program::Configuration::COMMUNICATION_PREFIX,
            domain,
            (first_channel + i) as u64,
        ]);
        tuples.extend_from_slice(payload);
    }
    tuples
}

#[test]
fn wg2_owns_addressable_component_blocks_after_wg1_frames_are_dropped() {
    let (records, _) = generated(Target::inputs());
    let a = witness::id!(program::worker_a);
    let width = M + 3;
    let native = native(Target::inputs()).0;
    let payloads: Vec<u64> = native.state().packets().flatten().copied().collect();
    let expected_left = packets(
        &payloads[..N * M],
        program::Configuration::REQUEST_DOMAIN,
        0,
    );
    let expected_right = packets(&payloads[N * M..], program::Configuration::REPLY_DOMAIN, N);
    let result = writer::write(writer::allocate(
        &records,
        4,
        &writer::BalancedStaticScheduler,
    ));
    for slot in 0..N {
        let range = slot * width..(slot + 1) * width;
        assert_eq!(
            result.permutation_tuple(a, 0, 0, slot),
            &expected_left[range.clone()]
        );
        // Call acceptance is the final right tuple, after the replies.
        assert_eq!(
            result.permutation_tuple(a, 0, 1, slot),
            &expected_right[range]
        );
    }
    drop(records);
    assert_eq!(result.images.permutation[0][a].instances, 1);
    assert_eq!(
        result.images.permutation[0][a].tuple(0, 0)[0],
        program::Configuration::COMMUNICATION_PREFIX
    );
    assert_eq!(
        result.images.permutation[0][a].tuple(0, 0).as_ptr(),
        result.images.permutation[0][a].words.as_ptr()
    );
}

#[test]
fn component_blocks_keep_ten_instances_distinct_across_workers() {
    let mut records = Vec::new();
    let mut state = program::State::default();
    let mut expected = Vec::new();
    for i in 0..10 {
        let input = std::array::from_fn(|j| 17 * i + j as u64);
        let (mut trace, _) = witness::wg1(&mut state, &input);
        let baseline = native(input).0;
        expected.push(packets(
            &baseline
                .state()
                .packets()
                .take(N)
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            program::Configuration::REQUEST_DOMAIN,
            i as usize * 2 * N,
        ));
        records.append(&mut trace);
    }
    let a = witness::id!(program::worker_a);
    let records = witness::FrozenRecords::new(state, records);
    for threads in [1, 8] {
        let result = writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ));
        let component = &result.images.permutation[0][a];
        assert_eq!(component.instances, 10);
        for (instance, expected) in expected.iter().enumerate() {
            assert_eq!(component.instance(instance), expected);
        }
    }
}

#[test]
fn wg2_computes_both_images_from_witness_even_for_inconsistent_advice() {
    use rcs::dsl::build::Image;
    let (state, mut records) = generated(Target::inputs()).0.into_parts();
    let r = &records[1];
    let mut replies = r.advice().to_vec();
    replies[0] = 0; // Valid key, wrong packet.
    records[1] = witness::Instance::new(r.component, r.inputs(), &replies);
    let records = witness::FrozenRecords::new(state, records);
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let matrices = witness::vspark::PROGRAM.load();
    for (id, c) in result.components.iter().enumerate() {
        let w = &result.images.witness[c.base.witness..c.base.witness + c.stride.witness];
        for (side, image) in [Image::Left, Image::Right].into_iter().enumerate() {
            assert_eq!(
                matrices.evaluate(id, image, w),
                result.permutation_instance(id, 0, side)
            );
        }
    }
    let a = witness::id!(program::worker_a);
    let b = witness::id!(program::worker_b);
    assert_ne!(
        result.permutation_tuple(a, 0, 1, 0),
        result.permutation_tuple(b, 0, 0, 0)
    );
}
