use crate::config::ProgramConfig;
use rcs::dsl::build::{Config, Dispatch, Port, Spawn, U};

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

const ID_BITS: usize = ProgramConfig::COMPONENT_ID_BITS;

impl Spawn<ID_BITS> for ProgramState {
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<ID_BITS>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        let [id] = target.words();
        let component = usize::try_from(id).expect("component ID overflow");
        dispatcher.dispatch(component, inputs, outputs);
    }
}
