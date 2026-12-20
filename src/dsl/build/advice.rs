//! Static advice declarations and the WG1 state boundary.
use super::*;

/// Implemented by the generated program for its concrete state. Passing the
/// complete state by reborrow keeps nested calls independent of Vec relocation.
pub trait Spawn: Sized {
    fn spawn(state: &mut State<Self>, component: usize, inputs: &[u64], outputs: &mut [u64]);
}

pub struct State<T> {
    pub program: T,
    records: Vec<Instance>,
}
impl<T> State<T> {
    pub fn new(program: T) -> Self {
        Self {
            program,
            records: Vec::new(),
        }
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
    pub fn into_parts(self) -> (T, Vec<Instance>) {
        (self.program, self.records)
    }
}
impl<T: Spawn> State<T> {
    pub fn spawn(&mut self, component: usize, inputs: &[u64], outputs: &mut [u64]) {
        T::spawn(self, component, inputs, outputs)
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
