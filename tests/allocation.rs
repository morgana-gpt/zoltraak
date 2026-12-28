use zoltraak_witness_runtime::{
    allocation::{AllocationPlan, Layout, take_words},
    discovery::Instance,
};

fn record(component: usize) -> Instance {
    Instance::new(component, &[], &[])
}

#[test]
fn stable_disjoint_ranges_in_each_buffer() {
    let a = Layout {
        witness: 2,
        boolean: 0,
        field: 2,
        permutation: [1, 3],
    };
    let b = Layout {
        witness: 1,
        boolean: 4,
        field: 0,
        permutation: [2, 1],
    };
    let records = [3, 0, 2, 3, 0, 3].map(record);
    let plan = AllocationPlan::new(&[a, b, Layout::ZERO, b], &records);
    let ranges = plan.components();
    assert_eq!(ranges.each_ref().map(|r| r.count), [2, 0, 1, 3]);
    assert_eq!(
        ranges[3].base,
        Layout {
            witness: 4,
            boolean: 0,
            field: 4,
            permutation: [2, 6]
        }
    );
    let mut storage = plan.allocate();
    assert_eq!(storage.witness.len(), 7);
    assert_eq!(storage.field.each_ref().map(|s| s.len()), [4; 3]);
    assert_eq!(storage.boolean.each_ref().map(|s| s.len()), [12; 3]);
    let start = storage.witness.as_ptr();
    let left = storage.permutation[0].as_ptr();
    let mut batches = plan.batches(&mut storage);
    let mut first = batches.next().unwrap();
    let empty = batches.next().unwrap();
    let last = batches.next().unwrap();
    assert!(batches.next().is_none());
    assert_eq!(first.indices, [1, 4]);
    assert_eq!(empty.indices, [2]);
    assert!(empty.destinations.witness.is_empty());
    assert_eq!(last.indices, [0, 3, 5]);

    let x = take_words::<2>(&mut first.destinations.witness);
    let y = take_words::<2>(&mut first.destinations.witness);
    assert_eq!(x.as_ptr(), start);
    assert_eq!(y.as_ptr(), start.wrapping_add(2));
    assert!(first.destinations.witness.is_empty());
    assert!(take_words::<0>(&mut first.destinations.boolean[0]).is_empty());

    let (one, two) = last.split_at(1);
    assert_eq!(one.indices, [0]);
    assert_eq!(two.indices, [3, 5]);
    assert_eq!(one.destinations.witness.as_ptr(), start.wrapping_add(4));
    assert_eq!(two.destinations.witness.as_ptr(), start.wrapping_add(5));
    assert_eq!(
        one.destinations.permutation[0].as_ptr(),
        left.wrapping_add(2)
    );
    assert_eq!(
        two.destinations.permutation[0].as_ptr(),
        left.wrapping_add(4)
    );
    assert_eq!(two.destinations.boolean.each_ref().map(|s| s.len()), [8; 3]);
    assert_eq!(two.destinations.permutation[1].len(), 2);
    assert!(empty.destinations.is_empty());
}

#[test]
fn no_records() {
    let plan = AllocationPlan::new(&[Layout::ZERO], &[]);
    let mut storage = plan.allocate();
    assert!(storage.witness.is_empty());
    assert!(plan.batches(&mut storage).next().is_none());
}

#[test]
#[should_panic(expected = "unknown component ID")]
fn reject_unknown_component() {
    AllocationPlan::new(&[Layout::ZERO], &[record(1)]);
}

#[test]
#[should_panic(expected = "witness layout overflow")]
fn reject_overflow_before_allocating() {
    let stride = Layout {
        witness: usize::MAX,
        ..Layout::ZERO
    };
    AllocationPlan::new(&[stride], &[record(0), record(0)]);
}

#[test]
fn padded_instances_do_not_share_a_word() {
    let mut b = rcs::dsl::build::Builder::new(&(), &[16, 64]);
    b.to_wtns(b.unconstr_input(0));
    b.to_wtns(b.unconstr_input(1));
    let component = b.finish();
    assert_eq!(component.witness.bits, 80);
    let layout = Layout {
        witness: component.witness.stride_words,
        ..Layout::ZERO
    };
    let plan = AllocationPlan::new(&[layout], &std::array::from_fn::<_, 4, _>(|_| record(0)));
    let mut storage = plan.allocate();
    assert_eq!(storage.witness.len(), 8);
    let batch = plan.batches(&mut storage).next().unwrap();
    let (first, rest) = batch.split_at(1);
    assert_eq!(first.destinations.witness.len(), 2);
    assert_eq!(rest.destinations.witness.len(), 6);
}

#[test]
#[should_panic(expected = "destination too short")]
fn fixed_size_borrow_cannot_cross_a_batch_boundary() {
    let layout = Layout {
        witness: 1,
        ..Layout::ZERO
    };
    let plan = AllocationPlan::new(&[layout, layout], &[record(0), record(1)]);
    let mut storage = plan.allocate();
    let mut first = plan.batches(&mut storage).next().unwrap();
    take_words::<2>(&mut first.destinations.witness);
}

#[test]
fn incomplete_group_schedules_never_publish_buffers() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use zoltraak_witness_runtime::{allocation::grouped, discovery::RecordSink};

    let layout = Layout {
        witness: 1,
        ..Layout::ZERO
    };
    let mut records = grouped::Records::<1>::default();
    records.record(0, &[], &[]);
    let groups = [records];
    for start in [false, true] {
        let result = catch_unwind(|| {
            grouped::write(
                &(),
                &[layout],
                &groups,
                None,
                |jobs| {
                    if start {
                        // Even a scheduler that swallows a worker panic must fail.
                        let _ = catch_unwind(AssertUnwindSafe(|| jobs[0].run()));
                    }
                },
                |_, _, _, _| panic!("interrupted writer"),
            )
        });
        assert!(result.is_err());
    }
}
