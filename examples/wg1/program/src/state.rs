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
