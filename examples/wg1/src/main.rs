mod execution;
mod harness;
pub mod program;

fn main() {
    harness::run(execution::run);
}
