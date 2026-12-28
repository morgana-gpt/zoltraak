#[path = "../common/harness.rs"]
mod harness;
#[cfg(feature = "no-alloc")]
#[path = "../common/no_alloc.rs"]
mod no_alloc;

fn main() {
    let threads = std::env::args()
        .nth(1)
        .map_or(1, |n| n.parse().expect("expected a thread count"));
    harness::run(witness::generate, threads, &writer::BalancedStaticScheduler);
}
