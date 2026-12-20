use rcs::dsl::build::{
    AdviceValue, Config, HasComponentId, HasScheduler, Program, Scheduler, component_registry,
    program_registry,
};
use wg1::{Log, arithmetic, branch, leaf, root, widths};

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

impl HasComponentId for ProgramState {
    type ComponentId = Target;
}

component_registry!(COMPONENTS: [root, branch, leaf, arithmetic, widths]);
program_registry!(COMPONENTS);

pub fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(Config::for_state::<ProgramState>())
        .unwrap()
}
