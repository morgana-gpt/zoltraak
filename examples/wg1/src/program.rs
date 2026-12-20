use rcs::dsl::build::{Config, Program, component_id_type, component_registry, program_registry};
use wg1::{arithmetic, branch, leaf, root, widths};

component_registry!(COMPONENTS: [root, branch, leaf, arithmetic, widths]);
program_registry!(COMPONENTS);

pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(Config {
            component_id: component_id_type!(wg1::Target),
            ..Config::default()
        })
        .unwrap()
}
