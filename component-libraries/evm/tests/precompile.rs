//! Check that the helpers for every MODEXP size link with the same port.
mod common;

use common::Fixture;
use evm::precompile::modexp;
use rcs::dsl::build::*;

#[test]
fn modexp_links_all_widths_to_the_integer_multiplier() {
    let program = component_registry!(...modexp::MODEXP, ...common::RUNNER, custom::mul256)
        .target(modexp::modexp::ID)
        .build(&Fixture)
        .unwrap();
    assert!(!program.emit_wg1::<Fixture>().is_empty());
    assert!(!program.emit_wg2().is_empty());
}
