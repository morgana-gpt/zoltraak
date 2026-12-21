use crate::config::ProgramConfig;
use rcs::dsl::build::{Config, Dispatch, Spawn, U};

#[derive(Default)]
pub struct ProgramState {
    pub log: Vec<u64>,
}

impl wg1::Log for ProgramState {
    fn append(&mut self, value: u64) -> u64 {
        self.log.push(value);
        self.log.len() as u64
    }
}

const ID_N: usize = ProgramConfig::COMPONENT_ID_N;

impl Spawn<ID_N> for ProgramState {
    fn spawn<D: Dispatch<Self>>(
        &mut self,
        target: U<ID_N>,
        inputs: &[u64],
        outputs: &mut [u64],
        dispatcher: &mut D,
    ) {
        let [id] = target.words();
        let component = usize::try_from(id).expect("component ID overflow");
        dispatcher.dispatch(self, component, inputs, outputs);
    }
}
