#[path = "../src/execution.rs"]
mod execution;
use program::ProgramState;
use rcs::dsl::build::{Builder, Config};
use rcs::dsl::build::{HasComponentId, HasScheduler, Instance, Spawn};
use wg1::{Log, append, double};

use wg1::branch as renamed_branch;

const BRANCH: usize = witness::id!(renamed_branch);
const LEAF: usize = witness::id!(wg1::leaf);

#[test]
fn nested_calls_and_state_reuse() {
    let (records, outputs) = execution::run();
    assert_eq!(outputs, [3, 3, 3]);
    assert_eq!(records.len(), 4);
    let mut out = [0; 3];
    // A second application can share the generated crate with different storage.
    #[derive(Default)]
    struct Counter {
        scheduler: rcs::dsl::build::Scheduler,
        calls: u64,
    }
    impl HasComponentId for Counter {
        type ComponentId = u16;
    }
    impl HasScheduler for Counter {
        fn scheduler(&mut self) -> &mut rcs::dsl::build::Scheduler {
            &mut self.scheduler
        }
    }
    impl Log for Counter {
        fn append(&mut self, _: u64) -> u64 {
            self.calls += 1;
            self.calls
        }
    }
    witness::impl_spawn!(Counter);
    let mut counter = Counter::default();
    let visits = witness::wg1(&mut counter, &[BRANCH as u64, 5], &mut out);
    assert_eq!(counter.calls, 3);
    assert_eq!(visits, records);
    assert_eq!(out, [3, 3, 3]);
    let mut state = ProgramState::default();
    let records = witness::wg1(&mut state, &[BRANCH as u64, 5], &mut out);
    assert_eq!(out, [3, 3, 3]);
    assert_eq!(state.log, [10, 10, 3]);
    assert_eq!(
        records,
        [
            Instance {
                component: witness::id!(wg1::root),
                inputs: vec![BRANCH as u64, 5],
                advice: vec![3, 3]
            },
            Instance {
                component: BRANCH,
                inputs: vec![5],
                advice: vec![1, 2]
            },
            Instance {
                component: LEAF,
                inputs: vec![10],
                advice: vec![1]
            },
            Instance {
                component: LEAF,
                inputs: vec![10],
                advice: vec![2]
            },
        ]
    );
    // Reuse application data while starting a fresh set of discovery records.
    let records = witness::wg1(&mut state, &[LEAF as u64, 5], &mut out);
    assert_eq!(state.log, [10, 10, 3, 5, 4]);
    assert_eq!(records.len(), 2);
    assert_eq!(out, [4, 4, 5]);

    let mut state = ProgramState::default();
    let mut result = [0; 7];
    let x = 0x12345678_9abcdef0_23456789_abcdef12u128;
    let scaled = rcs::E::new(x as u64, (x >> 64) as u64) * rcs::E::new(3, 5);
    let bits = scaled.c0 as u128 | ((scaled.c1 as u128) << 64);
    let v = ((bits << 63) ^ (bits >> 65)).rotate_left(64);
    state.spawn(
        witness::target::<ProgramState>(witness::id!(wg1::arithmetic)),
        &[x as u64, (x >> 64) as u64, 1, 0x1234],
        &mut result,
    );
    assert_eq!(
        result,
        [v as u64, (v >> 64) as u64, 0, 0, 0, 0x1234 << 48, 0xedcb]
    );
    let records = state.scheduler().take_records();
    assert_eq!(records[0].advice, &result[..3]);
    assert_eq!(state.log, [1, 77]);
}
#[test]
#[should_panic(expected = "advice argument width")]
fn reject_width_mismatch_at_build_time() {
    let mut b = Builder::new(Config::default(), &[4]);
    let x = b.input(0);
    double::apply(&mut b, [x]);
}

#[test]
#[should_panic(expected = "foreign component handle")]
fn reject_foreign_input_at_build_time() {
    let mut b = Builder::new(Config::default(), &[]);
    let x = Builder::new(Config::default(), &[6]).input(0);
    append::apply(&mut b, [x]);
}

#[path = "../src/program.rs"]
mod program;

#[test]
fn exported_images_match_sparse_rows() {
    use rcs::dsl::build::matrices::Definition;
    let built = program::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let matrices = &witness::matrices::PROGRAM;
    assert_eq!(matrices.root, built.root);
    assert_eq!(matrices.components.len(), built.components.len());
    assert_eq!(
        matrices
            .definitions
            .iter()
            .filter(|d| matches!(d, Definition::FieldScale([3, 5])))
            .count(),
        1
    );
    assert_eq!(matrices.components[matrices.root].inputs[0].1, 16);
    let arithmetic = &matrices.components[witness::id!(wg1::arithmetic)];
    assert_eq!(arithmetic.field.rows, 1);
    assert_eq!(arithmetic.boolean.rows, 16);
    assert_eq!(arithmetic.permutations[0].widths, [1, 128, 16]);
    for (id, c) in built.components.iter().enumerate() {
        let d = c.declaration();
        let exported = &matrices.components[id];
        assert_eq!(exported.witness_bits, c.witness.bits);
        for seed in [0, u64::MAX, 0x123456789abcdef0u64] {
            let w: Vec<_> = (0..c.witness.stride_words)
                .map(|i| seed.rotate_left(i as u32 * 11))
                .collect();
            for &image in d.maps.keys() {
                assert_eq!(
                    matrices.evaluate(id, image, &w),
                    d.evaluate(image, &w),
                    "{} {image:?}",
                    exported.symbol
                );
            }
        }
    }
}

#[test]
fn typed_and_raw_specializations() {
    let mut state = ProgramState::default();
    let x = 0xfedcba9876543210u64;
    let mut out = [0];
    state.spawn(
        witness::target::<ProgramState>(witness::id!(wg1::widths)),
        &[x, 0x4532, 0xa],
        &mut out,
    );
    assert_eq!(out, [((x ^ 0x4532 ^ 0xa) << 4).swap_bytes()]);
}

#[test]
fn opaque_ids_round_trip() {
    for &(_, index) in &witness::COMPONENT_IDS {
        assert_eq!(
            witness::registry_index::<ProgramState>(witness::target::<ProgramState>(index)),
            index
        );
    }
}
