use rcs::dsl::build::{HasScheduler, Instance, Scheduler};
use wg1::{Log, branch};
use witness::id;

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

witness::impl_spawn!(ProgramState);

pub fn run() -> (Vec<Instance>, Vec<u64>) {
    let mut state = ProgramState::default();
    let mut outputs = vec![0; 3];
    let instances = witness::wg1(&mut state, &[id!(branch) as u64, 5], &mut outputs);
    (instances, outputs)
}
