use crate::{ProgramConfig, root};
use rcs::dsl::build::{Program, component_registry, program_registry};
use wg1::{arithmetic, branch, leaf, widths};

component_registry!(COMPONENTS: [root, branch, leaf, arithmetic, widths], ProgramConfig);
program_registry!(COMPONENTS, ProgramConfig);

pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(&ProgramConfig { call_perm_id: 42 })
        .unwrap()
}

/// The target of the first call is an input to the root component.
pub fn inputs() -> [u64; 2] {
    [rcs::literal_id!(branch) as u64, 5]
}
