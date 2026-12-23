mod harness;
#[cfg(feature = "no-alloc")]
#[path = "../common/no_alloc.rs"]
mod no_alloc;
use rcs::dsl::build::Program;

fn generated(inputs: [u64; program::M]) -> harness::Trace<{ program::M }> {
    let mut state = program::State::default();
    let (records, outputs) = witness::wg1(&mut state, &inputs);
    (witness::FrozenRecords::new(state, records), outputs)
}
fn main() {
    let threads = std::env::args()
        .nth(1)
        .map_or(1, |s| s.parse().expect("expected a thread count"));
    harness::run(
        program::Target::inputs(),
        program::N,
        program::reference::generate::<
            { witness::id!(program::root) },
            { witness::id!(program::worker_a) },
            { witness::id!(program::worker_b) },
        >,
        generated,
        threads,
    );
}
