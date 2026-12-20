use crate::program::ProgramState;
use rcs::dsl::build::Instance;
use wg1::branch;
use witness::id;

witness::impl_spawn!(ProgramState);

pub fn run() -> (Vec<Instance>, Vec<u64>) {
    let mut state = ProgramState::default();
    let mut outputs = vec![0; 3];
    let instances = witness::wg1(&mut state, &[id!(branch) as u64, 5], &mut outputs);
    (instances, outputs)
}
