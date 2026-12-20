mod harness;
mod program;

witness::impl_spawn!(program::ProgramState);

fn main() {
    harness::run(|| program::run(witness::wg1));
}
