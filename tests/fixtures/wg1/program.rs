use rcs::dsl::build::*;
use wg1::{Log, arithmetic, branch, leaf, root};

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

component_registry!(COMPONENTS:[root,branch,leaf,arithmetic]);
program_registry!(COMPONENTS);

#[allow(dead_code)] // Used by xtask, not by witness execution.
pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(Config::default())
        .unwrap()
}
