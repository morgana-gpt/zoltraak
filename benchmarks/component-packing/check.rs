//! Complete-proof controller entry point; uses the identical benchmark driver.
#[path = "compare.rs"]
mod driver;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    driver::main()
}
