//! Runs without libtest threads so the process-wide counter has no unrelated traffic.
#[path = "../../common/no_alloc.rs"]
mod guard;

use rcs::dsl::build::{Program, advice};

#[advice(pure)]
fn allocating(x: u64) -> u64 {
    *std::hint::black_box(Box::new(x))
}

fn main() {
    let (mut records, _) = witness::generate();
    let mut state = <program::Target as Program>::State::default();
    records.extend(witness::wg1_at(
        &mut state,
        witness::id!(wg1::arithmetic),
        &[7, 8, 1, 9],
        &mut [0; 7],
    ));
    records.extend(witness::wg1_at(
        &mut state,
        witness::id!(wg1::widths),
        &[1, 2, 3],
        &mut [0],
    ));
    drop(state);
    for threads in [1, 2, 4, 8] {
        let prepared = writer::allocate(&records, threads, &writer::BalancedStaticScheduler);
        let result = guard::check(|| writer::write(prepared));
        assert_eq!(result.images.witness.len(), 23);
    }

    // Negative control through the same pure-advice adapter called by generated code.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let plan = writer::plan(&records);
    let mut buffers = plan.allocate();
    let workers = zoltraak_witness_runtime::distribution::Workers::prepare(
        &plan,
        2,
        &writer::BalancedStaticScheduler,
        |_, _| allocating::invoke([&[7]], [&mut [0]]),
    );
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        guard::check(|| workers.run(&plan, &mut buffers, &records, |_, _| {}));
    }))
    .unwrap_err();
    assert!(
        failure
            .downcast_ref::<String>()
            .unwrap()
            .contains("WG2 allocated")
    );
    assert!(std::panic::catch_unwind(|| guard::check(|| panic!("writer aborted"))).is_err());
    std::panic::set_hook(hook);
    guard::check(|| ());
}
