use super::{BuiltComponent, Definition, Step, Tuple};
use crate::dsl::build::BuiltProgram;
use std::sync::Arc;

pub(in super::super) struct Assembly {
    program: BuiltProgram,
}
impl Default for Assembly {
    fn default() -> Self {
        use crate::dsl::build::{component_registry, custom::keccak};
        let program = component_registry!(keccak)
            .target(keccak::ID)
            .build(&())
            .unwrap();
        Self::from_program(program)
    }
}
impl Assembly {
    pub fn idle(&mut self, tag: u64) {
        let mut b = super::Builder::new(1, 0);
        b.right.push(vec![super::C(tag)]);
        self.add("header.idle", b.finish(None, vec![]));
    }
    pub fn from_program(mut program: BuiltProgram) -> Self {
        // A new layout pass keeps only the linked DSL prefix.
        program.symbols.truncate(program.components.len());
        program.paths.truncate(program.components.len());
        program.dispatch.truncate(program.components.len());
        Self { program }
    }
    pub fn len(&self) -> usize {
        self.program.components.len()
    }
    pub fn add(&mut self, name: &'static str, definition: Definition) -> Kernel {
        if let Some(id) = definition.id {
            assert_eq!(self.len(), id);
        }
        let index = self.len();
        self.program.paths.push(vec![index]);
        self.program.dispatch.push(vec![(index, index)]);
        self.program.symbols.push(name);
        self.program.components.push(definition.component);
        Kernel(Arc::new(definition.plan))
    }
    pub fn finish(mut self) -> BuiltProgram {
        self.program.root = if super::super::DIRECT {
            super::super::fold::ROOT
        } else {
            super::super::ENTRY as usize
        };
        self.program
    }
}
#[cfg_attr(not(feature = "prover"), allow(dead_code))]
pub(in super::super) struct Kernel(Arc<Plan>);

#[cfg_attr(not(feature = "prover"), allow(dead_code))]
pub(super) struct Plan {
    args: usize,
    words: usize,
    steps: Vec<Step>,
    stores: Vec<(usize, usize, u64)>,
    stride: usize,
    sends: Vec<Tuple>,
    results: Tuple,
}

impl Plan {
    pub(super) fn new(
        args: usize,
        words: usize,
        steps: Vec<Step>,
        slots: Vec<usize>,
        c: &BuiltComponent,
        sends: Vec<Tuple>,
        results: Tuple,
    ) -> Self {
        let mut stores = Vec::new();
        assert_eq!(slots.len(), c.witnesses().count());
        for (x, j) in c.witnesses().zip(slots) {
            for part in c.witness.parts(x.location) {
                let mut src = part.logical;
                let mut dst = part.offset;
                let mut left = part.bits;
                while left > 0 {
                    let count = left.min(64 - src % 64).min(64 - dst % 64);
                    stores.push((j * 64 + src, dst, u64::MAX >> (64 - count)));
                    src += count;
                    dst += count;
                    left -= count;
                }
            }
        }
        Self {
            args,
            words,
            steps,
            stores,
            stride: c.witness.stride_words,
            sends,
            results,
        }
    }
}

#[cfg(feature = "prover")]
use crate::{Error, Result, description::WordSource};
#[cfg(feature = "prover")]
pub(in super::super) enum Request<'a> {
    Call(usize, &'a [u64]),
    Event {
        current: u64,
        observe: bool,
        bits: u32,
    },
}
#[cfg(feature = "prover")]
pub(in super::super) struct Frame {
    words: Vec<u64>,
    witness: Vec<u64>,
}
#[cfg(feature = "prover")]
impl Frame {
    pub fn emit(self, id: usize, out: &mut [Vec<Vec<u64>>]) {
        out[id].push(self.witness);
    }
}

#[cfg(feature = "prover")]
fn eval(e: &super::Expr, words: &[u64]) -> primitives::field::F128 {
    use primitives::field::{F64, F128};
    let mut sum = F128::from_limbs(e.0.constant);
    for &(index, k) in &e.0.terms {
        let v = words[index as usize];
        sum += match k {
            [1, 0] => F128::new(v, 0),
            [0, 1] => F128::new(0, v),
            _ => F128::from_limbs(k).mul_base(F64(v)),
        };
    }
    sum
}

#[cfg(feature = "prover")]
impl Kernel {
    pub fn messages<'a>(&'a self, f: &'a Frame) -> impl Iterator<Item = (&'a Tuple, &'a [u64])> {
        self.0.sends.iter().map(|t| (t, f.words.as_slice()))
    }
    pub fn sent(&self, tag: u64, f: &Frame) -> Option<Vec<u64>> {
        self.messages(f)
            .find(|(t, row)| t[0].evaluate(row) == tag)
            .map(|(t, row)| t[1..].iter().map(|w| w.evaluate(row)).collect())
    }
    pub fn receipts(&self, tag: u64, f: &Frame) -> Vec<Vec<u64>> {
        self.messages(f)
            .filter(|(t, _)| t[0] == WordSource::Constant(tag))
            .map(|(t, row)| t[1..].iter().map(|w| w.evaluate(row)).collect())
            .collect()
    }
    pub fn run(
        &self,
        args: &[u64],
        advice: &[u64],
        mut call: impl FnMut(usize, &[u64]) -> Result<Vec<u64>>,
    ) -> Result<(Frame, Vec<u64>)> {
        self.run_io(args, advice, |r| match r {
            Request::Call(id, x) => call(id, x),
            _ => Err(Error::Statement("missing transcript")),
        })
    }
    pub fn run_io(
        &self,
        args: &[u64],
        mut advice: &[u64],
        mut solve: impl FnMut(Request) -> Result<Vec<u64>>,
    ) -> Result<(Frame, Vec<u64>)> {
        let plan = &self.0;
        if args.len() != plan.args {
            return Err(Error::Statement("root argument length"));
        }
        let mut words = Vec::with_capacity(plan.words);
        words.extend_from_slice(args);
        let mut call_args = Vec::new();
        for step in &plan.steps {
            let get = |w: &WordSource| w.evaluate(&words);
            match step {
                Step::Advice(n) => {
                    let (v, rest) = advice
                        .split_at_checked(*n)
                        .ok_or(Error::Statement("missing root advice"))?;
                    words.extend_from_slice(v);
                    advice = rest;
                }
                Step::Event(at, on, observe, bits) => {
                    let current = get(at);
                    if get(on) == 0 {
                        words.extend([current, 0, 0]);
                    } else {
                        let v = solve(Request::Event {
                            current,
                            observe: *observe,
                            bits: get(bits) as u32,
                        })?;
                        if v.len() != 3 {
                            return Err(Error::Statement("root event length"));
                        }
                        words.extend(v);
                    }
                }
                Step::Call(id, params, n) => {
                    call_args.clear();
                    call_args.extend(params.iter().map(get));
                    let v = solve(Request::Call(get(id) as usize, &call_args))?;
                    if v.len() != *n {
                        return Err(Error::Statement("root call result length"));
                    }
                    words.extend(v);
                }
                Step::And(a, b) => {
                    // Builder::bit ensures unit coefficients on single bits.
                    let bit = |e: &super::Expr| {
                        e.0.terms
                            .iter()
                            .fold(e.0.constant[0], |v, &(i, _)| v ^ words[i as usize])
                    };
                    words.push(bit(a) & bit(b));
                }
                Step::MulBase(a, b) => {
                    use primitives::field::F64;
                    let x = F64(eval(a, &words).c0);
                    let y = F64(eval(b, &words).c0);
                    words.push((x * y).0);
                }
                Step::Mul(a, b) => {
                    let product = eval(a, &words) * eval(b, &words);
                    words.extend(product.to_limbs());
                }
                Step::Inverse(a) => {
                    let v = eval(a, &words);
                    if v.is_zero() {
                        return Err(Error::Statement("zero denominator in root witness"));
                    }
                    words.extend(v.inv().to_limbs());
                }
                Step::Field(a, both) => {
                    let v = eval(a, &words);
                    words.push(v.c0);
                    if *both {
                        words.push(v.c1);
                    }
                }
                Step::Slice(w, start, n) => words.push((get(w) >> start) & (u64::MAX >> (64 - n))),
                Step::Sum(a, b) => words.push(get(a).wrapping_add(get(b))),
            }
        }
        if !advice.is_empty() {
            return Err(Error::Statement("extra root advice"));
        }
        debug_assert_eq!(words.len(), plan.words);
        let mut witness = vec![0; plan.stride];
        for &(src, dst, mask) in &plan.stores {
            witness[dst / 64] |= ((words[src / 64] >> (src % 64)) & mask) << (dst % 64);
        }
        let values = plan.results.iter().map(|x| x.evaluate(&words)).collect();
        Ok((Frame { words, witness }, values))
    }
}
