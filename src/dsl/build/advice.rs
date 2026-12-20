//! Static advice declarations and the WG1 state boundary.
use super::*;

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

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Scalar,
    Tuple,
    Array,
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Advice {
    pub path: &'static str,
    pub stateful: bool,
    pub inputs: &'static [usize],
    pub borrowed: &'static [bool],
    pub outputs: &'static [usize],
    pub shape: Shape,
}

#[derive(Debug)]
pub(super) struct Site {
    pub decl: Advice,
    pub args: Vec<AffineUN>,
    pub results: Vec<AffineUN>,
}
impl Builder {
    /// Used by the typed constructor emitted by #[advice].
    #[doc(hidden)]
    pub fn advise<const N: usize>(&mut self, decl: Advice, args: &[AffineUN]) -> [AffineUN; N] {
        assert_eq!(args.len(), decl.inputs.len(), "advice arity");
        for (&x, &n) in args.iter().zip(decl.inputs) {
            self.validate(x);
            assert_eq!(x.n, n, "advice argument width for {}", decl.path);
        }
        assert_eq!(N, decl.outputs.len());
        let results = std::array::from_fn(|i| self.witness(decl.outputs[i]));
        self.data.graph.advice.push(Site {
            decl,
            args: args.to_vec(),
            results: results.to_vec(),
        });
        results
    }
}
