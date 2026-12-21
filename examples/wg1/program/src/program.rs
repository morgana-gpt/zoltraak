use crate::{ProgramConfig, root};
use rcs::dsl::build::{Program, component_registry};
use wg1::{arithmetic, branch, widths};

component_registry!(COMPONENTS: [root, ...wg1::CALLS, arithmetic, widths]);

pub fn build() -> Program {
    COMPONENTS
        .target(root::ID)
        .build(&ProgramConfig { call_perm_id: 42 })
        .unwrap()
}

/// The target of the first call is an input to the root component.
pub fn inputs() -> [u64; 2] {
    [rcs::literal_id!(COMPONENTS; branch) as u64, 5]
}
