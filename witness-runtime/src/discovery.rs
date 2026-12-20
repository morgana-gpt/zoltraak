//! State capabilities and records shared by generated WG1 and its caller.

/// Used in a const block by the generated witness crate's id! macro.
pub const fn component_id(table: &[(&str, usize)], symbol: &str) -> usize {
    let key = symbol.as_bytes();
    let mut i = 0;
    while i < table.len() {
        let (name, id) = table[i];
        let candidate = name.as_bytes();
        if candidate.len() == key.len() {
            let mut j = 0;
            while j < key.len() && candidate[j] == key[j] {
                j += 1;
            }
            if j == key.len() {
                return id;
            }
        }
        i += 1;
    }
    panic!("component is absent from the generated witness registry")
}

/// Generated for the program's state. A child can use all the same capabilities.
pub trait Spawn {
    fn spawn(&mut self, component: usize, inputs: &[u64], outputs: &mut [u64]);
}

/// Return the same scheduler throughout one discovery run.
pub trait HasScheduler {
    fn scheduler(&mut self) -> &mut Scheduler;
}

/// Discovery records owned by the program. Generated code retains only the
/// instance index across advice calls, so nested visits can grow the vector.
#[derive(Default)]
pub struct Scheduler {
    records: Vec<Instance>,
}
impl Scheduler {
    pub fn take_records(&mut self) -> Vec<Instance> {
        std::mem::take(&mut self.records)
    }

    #[doc(hidden)]
    pub fn begin(&mut self, component: usize, inputs: &[u64]) -> usize {
        let index = self.records.len();
        self.records.push(Instance {
            component,
            inputs: inputs.to_vec(),
            advice: Vec::new(),
        });
        index
    }
    #[doc(hidden)]
    pub fn record(&mut self, index: usize, values: &[u64]) {
        self.records[index].advice.extend_from_slice(values);
    }
}

/// One record per visit in discovery order. Values are little-endian limbs.
/// Stateful results are concatenated in static site order within this instance.
#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    pub component: usize,
    pub inputs: Vec<u64>,
    pub advice: Vec<u64>,
}
