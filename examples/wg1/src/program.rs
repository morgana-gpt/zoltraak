use rcs::dsl::build::{Config, Program, component_registry, program_registry};
use wg1::{arithmetic, branch, leaf, root};

component_registry!(COMPONENTS: [root, branch, leaf, arithmetic]);
program_registry!(COMPONENTS);

pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(Config::default())
        .unwrap()
}
