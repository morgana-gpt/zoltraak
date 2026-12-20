#[path = "../src/program.rs"]
mod program;
use program::ProgramState;
use rcs::dsl::build::{Builder, Config};
use rcs::dsl::build::{HasScheduler, Instance, Spawn};
use wg1::{Log, append, double};

witness::impl_spawn!(ProgramState);

#[test]
fn nested_calls_and_state_reuse() {
    let (records, outputs) = program::run(witness::wg1);
    assert_eq!(outputs, [3, 3, 3]);
    assert_eq!(records.len(), 4);
    let mut out = [0; 3];
    // A second application can share the generated crate with different storage.
    #[derive(Default)]
    struct Counter {
        scheduler: rcs::dsl::build::Scheduler,
        calls: u64,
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
    let visits = witness::wg1(&mut counter, &[1, 5], &mut out);
    assert_eq!(counter.calls, 3);
    assert_eq!(visits.len(), 4);
    assert_eq!(out, [3, 3, 3]);
    let mut state = ProgramState::default();
    let records = witness::wg1(&mut state, &[1, 5], &mut out);
    assert_eq!(out, [3, 3, 3]);
    assert_eq!(state.log, [10, 10, 3]);
    assert_eq!(
        records,
        [
            Instance {
                component: 0,
                inputs: vec![1, 5],
                advice: vec![3, 3]
            },
            Instance {
                component: 1,
                inputs: vec![5],
                advice: vec![1, 2]
            },
            Instance {
                component: 2,
                inputs: vec![10],
                advice: vec![1]
            },
            Instance {
                component: 2,
                inputs: vec![10],
                advice: vec![2]
            },
        ]
    );
    // Reuse application data while starting a fresh set of discovery records.
    let records = witness::wg1(&mut state, &[2, 5], &mut out);
    assert_eq!(state.log, [10, 10, 3, 5, 4]);
    assert_eq!(records.len(), 2);
    assert_eq!(out, [4, 4, 5]);

    let mut state = ProgramState::default();
    let mut result = [0; 7];
    let x = 0x12345678_9abcdef0_23456789_abcdef12u128;
    let v = ((x << 63) ^ (x >> 65)).rotate_left(64);
    state.spawn(3, &[x as u64, (x >> 64) as u64, 1, 0x1234], &mut result);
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
