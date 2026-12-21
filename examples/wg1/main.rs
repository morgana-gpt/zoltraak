mod harness;
#[cfg(feature = "no-alloc")]
mod no_alloc;

fn main() {
    harness::run(witness::generate);
}
