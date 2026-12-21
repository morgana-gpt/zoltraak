use program::{Memory, RamAccess, Target};
use rcs::dsl::build::Program;

#[test]
fn trace_matches_both_permutations() {
    let mut memory = Memory::default();
    let records = witness::wg1(&mut memory, &[], &mut []);
    assert_eq!(memory.0, [(10, 0), (40, 2)]);
    assert_eq!(records.len(), 3);
    assert_eq!(records[1].advice, [0, 0]);
    assert_eq!(records[2].advice, [1, 0]);
    let write = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
    };
    let result = write(1);
    let images = result.images;
    assert_eq!(images, write(4).images);
    assert_eq!(writer::DOMAINS, [0, 1]);
    // Width buckets can separate lanes of a tuple. Decode the actual images
    // using each component's logical tuple positions before comparing sides.
    let built = Target::build();
    for (p, domain) in writer::DOMAINS.into_iter().enumerate() {
        let mut tuples = [Vec::new(), Vec::new()];
        for (component, range) in built.components.iter().zip(result.components) {
            let permutation = &component.permutations[&domain];
            for (side, layout) in permutation.sides.iter().enumerate() {
                let width = range.stride.permutations[p][side];
                for j in 0..range.count {
                    let start = range.base.permutations[p][side] + j * width;
                    let words = &images.permutations[p][side][start..start + width];
                    for tuple in &layout.tuples {
                        let data: Vec<_> = tuple
                            .iter()
                            .flat_map(|x| layout.layout.read(words, x.location))
                            .collect();
                        tuples[side].push(data);
                    }
                }
            }
        }
        let [mut left, mut right] = tuples;
        left.sort();
        right.sort();
        assert_eq!(left, right);
    }
    assert_eq!(
        &*images.permutations[1][0],
        &[0, 10, 1, 20, 1 + (1 << 32), 30, 1 + (2 << 32), 40]
    );
}

#[test]
fn timestamp_constraints_reject_corrupt_records() {
    let built = Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let id = witness::id!(program::ram);
    let valid = |previous, gap, time| {
        let records = [witness::Instance {
            component: id,
            inputs: vec![1, 20, 30, time],
            advice: vec![previous, gap],
        }];
        let result = writer::write(writer::allocate(
            &records,
            1,
            &writer::BalancedStaticScheduler,
        ));
        built.components[id].satisfies(&result.images.witness)
    };
    let max = u64::from(u32::MAX);
    assert!(valid(0, 0, 1));
    assert!(valid(1, 0, 2));
    assert!(valid(17, max - 18, max));
    assert!(!valid(1, 0, 1));
    assert!(!valid(1, 1, 2));
    assert!(!valid(max, 0, 0));
    assert!(!valid(max, 1, 1));
}

#[test]
fn failed_access_does_not_change_memory() {
    for args in [
        [1, 30, 99, 3],
        [1, 40, 99, 2],
        [1, 40, 99, 1],
        [2, 0, 99, 3],
    ] {
        let mut memory = Memory::default();
        witness::wg1(&mut memory, &[], &mut []);
        let [idx, r, w, t] = args;
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || memory.access(idx as u32, r, w, t as u32)
            ))
            .is_err()
        );
        assert_eq!(memory.0, [(10, 0), (40, 2)]);
    }
}
