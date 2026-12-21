use rcs::dsl::build::{
    AdviceValue, Config, HasComponentId, HasScheduler, HasSpawnId, Program, Scheduler,
    component_registry, program_registry,
};
use wg1::{HasCallPermutation, Log, arithmetic, branch, leaf, root, widths};

/// An opaque 16-bit registry index. Only the dispatcher needs its encoding.
pub struct Target(u16);
impl AdviceValue for Target {
    const N: usize = u16::N;
    fn decode(words: &[u64]) -> Self {
        Self(u16::decode(words))
    }
    fn encode(self, words: &mut [u64]) {
        self.0.encode(words)
    }
}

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

impl HasSpawnId for ProgramState {
    type ComponentId = Target;
}

struct ProgramConfig {
    call_perm_id: usize,
}

impl HasComponentId for ProgramConfig {
    fn component_id_n(&self) -> usize {
        <ProgramState as HasSpawnId>::ComponentId::N
    }
}

impl Config for ProgramConfig {}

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
