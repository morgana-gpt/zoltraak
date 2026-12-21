use rcs::dsl::build::{
    Config, HasScheduler, Program, Scheduler, component_registry, program_registry,
};
use wg1::{HasCallPermutation, Log, arithmetic, branch, leaf, root, widths};

#[derive(Default)]
pub struct ProgramState {
    pub log: Vec<u64>,
    discovery: Scheduler,
}

impl HasScheduler for ProgramState {
    fn scheduler(&mut self) -> &mut Scheduler {
        &mut self.discovery
    }
}

impl Log for ProgramState {
    fn append(&mut self, value: u64) -> u64 {
        self.log.push(value);
        self.log.len() as u64
    }
}

struct ProgramConfig {
    call_perm_id: usize,
}

impl Config for ProgramConfig {
    const COMPONENT_ID_N: usize = 4;
    const FIELD_BITS: usize = 128;
}

impl HasCallPermutation for ProgramConfig {
    fn call_perm_id(&self) -> usize {
        self.call_perm_id
    }
}

component_registry!(COMPONENTS: [root, branch, leaf, arithmetic, widths], ProgramConfig);
program_registry!(COMPONENTS, ProgramConfig);

pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(&ProgramConfig { call_perm_id: 42 })
        .unwrap()
}
