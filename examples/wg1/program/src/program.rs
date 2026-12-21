use crate::{components::root, config::ProgramConfig, state::ProgramState};
use rcs::dsl::build::{BuiltProgram, Program, component_registry, literal_id};
use wg1::{arithmetic, branch, widths};

component_registry!(COMPONENTS: [root, ...wg1::CALLS, arithmetic, widths]);

pub struct MyProgram;

impl Program for MyProgram {
    type Config = ProgramConfig;
    type State = ProgramState;
    type Inputs = [u64; 2];

    fn build() -> BuiltProgram {
        COMPONENTS
            .target(root::ID)
            .build(&ProgramConfig { call_perm_id: 42 })
            .unwrap()
    }

    fn inputs() -> Self::Inputs {
        [literal_id!(COMPONENTS; branch) as u64, 5]
    }
}
