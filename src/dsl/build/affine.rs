//! WGC extraction of binary affine maps from native Rust helpers.
//! Each scalar is one lane, with bit zero least significant. Arrays and
//! tuples flatten recursively in declaration order. Constants occupy no lanes.
use super::E;
use std::{
    collections::{HashMap, hash_map::RandomState},
    fmt,
    hash::BuildHasher,
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    UInt(usize),
    Bytes(usize),
    Scalar { ty: &'static str, bits: usize },
    Array(Box<Shape>, usize),
    Tuple(Vec<Shape>),
}

impl Shape {
    pub(super) fn flatten(&self, widths: &mut Vec<usize>) {
        match self {
            Self::UInt(n) | Self::Bytes(n) => widths.push(*n),
            Self::Scalar { bits, .. } => widths.push(*bits),
            Self::Array(element, count) => {
                for _ in 0..*count {
                    element.flatten(widths);
                }
            }
            Self::Tuple(fields) => {
                for field in fields {
                    field.flatten(widths);
                }
            }
        }
    }
}

/// Native signature retained for direct Rust calls, including the original
/// positions of specialization arguments.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Argument {
    Input(Shape),
    OutputBuffer(usize),
    Constant { ty: &'static str, value: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NativeFunction {
    pub path: &'static str,
    pub widths: Vec<usize>,
    pub arguments: Vec<Argument>,
    pub output: Shape,
}

/// XOR a contiguous run of input bits into one output lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AffineTerm<S = usize> {
    pub source: S,
    pub src_offset: usize,
    pub dst_offset: usize,
    pub length: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AffineExpr<S = usize> {
    pub bits: usize,
    pub constant: Vec<u64>,
    pub terms: Vec<AffineTerm<S>>,
}

use super::{AffineUN, Builder};
use std::sync::OnceLock;

pub trait Helper {
    type Args;
    type Output;
    fn bind<C: super::Config>(b: &mut Builder<C>, args: Self::Args) -> Self::Output;
}
pub fn uint(n: usize) -> Shape {
    assert!(
        (1..=super::uint::MAX_BITS).contains(&n),
        "unsupported U<{n}>"
    );
    Shape::UInt(n)
}
pub fn bytes(n: usize) -> Shape {
    assert!(
        n % 8 == 0 && (8..=super::uint::MAX_BITS).contains(&n),
        "expected a whole-byte width"
    );
    Shape::Bytes(n)
}
pub trait Handles: Sized {
    fn flatten(self, dst: &mut Vec<AffineUN>);
    fn take(src: &mut std::vec::IntoIter<AffineUN>) -> Self;
}
impl Handles for AffineUN {
    fn flatten(self, dst: &mut Vec<AffineUN>) {
        dst.push(self)
    }
    fn take(src: &mut std::vec::IntoIter<AffineUN>) -> Self {
        src.next().unwrap()
    }
}
impl<T: Handles, const N: usize> Handles for [T; N] {
    fn flatten(self, dst: &mut Vec<AffineUN>) {
        for t in self {
            t.flatten(dst)
        }
    }
    fn take(src: &mut std::vec::IntoIter<AffineUN>) -> Self {
        std::array::from_fn(|_| T::take(src))
    }
}
macro_rules! tuples {
    () => {};
    ($head:ident $($tail:ident)*) => {
        impl<$head:Handles,$($tail:Handles),*> Handles for ($head,$($tail,)*) {
            #[allow(non_snake_case)]
            fn flatten(self,dst:&mut Vec<AffineUN>){
                let ($head,$($tail,)*)=self;
                $head.flatten(dst);
                $($tail.flatten(dst);)*
            }
            fn take(src:&mut std::vec::IntoIter<AffineUN>)->Self {
                ($head::take(src),$($tail::take(src),)*)
            }
        }
        tuples!($($tail)*);
    };
}
tuples!(A B C D E1 F G H I J K L);

#[derive(Debug)]
pub enum AffineDefinition {
    Binary(BinaryDefinition),
    FieldScale(E),
}
pub type Output = AffineExpr<usize>;
#[derive(Debug)]
pub struct BinaryDefinition {
    pub native: NativeFunction,
    pub input_bits: Vec<usize>,
    pub output_bits: Vec<usize>,
    pub(super) extracted: OnceLock<Vec<Output>>,
}
impl BinaryDefinition {
    pub fn outputs(&self) -> &[Output] {
        self.extracted
            .get()
            .expect("run WGC before reading affine matrices")
    }
    pub fn extract(&self, call: impl Fn(&[Vec<u64>]) -> Vec<Vec<u64>>) -> Result<(), AffineError> {
        if self.extracted.get().is_none() {
            let outputs = probe(self.native.path, &self.input_bits, &self.output_bits, call)?;
            self.extracted
                .set(outputs)
                .expect("concurrent affine extraction");
        }
        Ok(())
    }
}
impl Output {
    fn evaluate(&self, inputs: &[Vec<u64>]) -> Vec<u64> {
        let mut out = self.constant.clone();
        for t in &self.terms {
            super::wiring::chunks(t.src_offset, t.dst_offset, t.length, |s, d, mask| {
                out[d / 64] ^= ((inputs[t.source][s / 64] >> (s % 64)) & mask) << (d % 64);
            });
        }
        out
    }
}
impl AffineDefinition {
    pub fn evaluate(&self, inputs: &[Vec<u64>]) -> Vec<Vec<u64>> {
        match self {
            Self::Binary(b) => b.outputs().iter().map(|o| o.evaluate(inputs)).collect(),
            Self::FieldScale(k) => {
                let p = *k * E::new(inputs[0][0], inputs[0][1]);
                vec![vec![p.c0, p.c1]]
            }
        }
    }
}
#[derive(Debug)]
pub struct AffineError {
    pub path: &'static str,
    pub inputs: Vec<Vec<u64>>,
    pub output: usize,
    pub native: Vec<u64>,
    pub extracted: Vec<u64>,
}
impl fmt::Display for AffineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} failed affine validation for {:?} at output {} (native {:?}, extracted {:?})",
            self.path, self.inputs, self.output, self.native, self.extracted
        )
    }
}
impl std::error::Error for AffineError {}

#[derive(Default)]
pub struct AffineCache {
    scales: HashMap<(u64, u64), Arc<AffineDefinition>>,
    definitions: HashMap<NativeFunction, Arc<AffineDefinition>>,
}
impl AffineCache {
    pub(super) fn scale(&mut self, k: E) -> Arc<AffineDefinition> {
        self.scales
            .entry((k.c0, k.c1))
            .or_insert_with(|| Arc::new(AffineDefinition::FieldScale(k)))
            .clone()
    }
    pub(super) fn bind(&mut self, native: NativeFunction) -> Arc<AffineDefinition> {
        self.definitions
            .entry(native)
            .or_insert_with_key(|native| {
                let mut input_bits = vec![];
                for arg in &native.arguments {
                    if let Argument::Input(s) = arg {
                        s.flatten(&mut input_bits);
                    }
                }
                let mut output_bits = vec![];
                native.output.flatten(&mut output_bits);
                Arc::new(AffineDefinition::Binary(BinaryDefinition {
                    native: native.clone(),
                    input_bits,
                    output_bits,
                    extracted: OnceLock::new(),
                }))
            })
            .clone()
    }
}

/// Called from WGC after the specialized functions have been compiled.
pub fn probe(
    path: &'static str,
    input_bits: &[usize],
    output_bits: &[usize],
    call: impl Fn(&[Vec<u64>]) -> Vec<Vec<u64>>,
) -> Result<Vec<Output>, AffineError> {
    let mut input: Vec<_> = input_bits
        .iter()
        .map(|w| vec![0u64; w.div_ceil(64)])
        .collect();
    let checked = |input: &[Vec<u64>]| {
        let values = call(input);
        assert_eq!(values.len(), output_bits.len());
        for (v, width) in values.iter().zip(output_bits) {
            super::layout::check(*width, v);
        }
        values
    };
    let mut outputs: Vec<Output> = checked(&input)
        .into_iter()
        .zip(output_bits)
        .map(|(constant, w)| AffineExpr {
            bits: *w,
            constant,
            terms: vec![],
        })
        .collect();
    // Track the latest run on each diagonal without a dense binary matrix.
    for (source, &bits) in input_bits.iter().enumerate() {
        let mut diagonals: Vec<_> = output_bits
            .iter()
            .map(|&w| vec![usize::MAX; bits + w - 1])
            .collect();
        for src in 0..bits {
            input[source][src / 64] = 1u64 << (src % 64);
            let values = checked(&input);
            input[source][src / 64] = 0;
            for ((out, value), last) in outputs.iter_mut().zip(values).zip(&mut diagonals) {
                for (word, (v, c)) in value.iter().zip(&out.constant).enumerate() {
                    let mut column = v ^ c;
                    while column != 0 {
                        let dst = word * 64 + column.trailing_zeros() as usize;
                        column &= column - 1;
                        let index = &mut last[bits - 1 - src + dst];
                        if let Some(term) = out.terms.get_mut(*index)
                            && term.src_offset + term.length == src
                        {
                            term.length += 1;
                        } else {
                            *index = out.terms.len();
                            out.terms.push(AffineTerm {
                                source,
                                src_offset: src,
                                dst_offset: dst,
                                length: 1,
                            });
                        }
                    }
                }
            }
        }
    }
    let random = RandomState::new();
    for trial in 0..=32 {
        for (i, (words, &bits)) in input.iter_mut().zip(input_bits).enumerate() {
            for (j, v) in words.iter_mut().enumerate() {
                *v = if trial == 0 {
                    u64::MAX
                } else {
                    random.hash_one((trial, i, j))
                };
            }
            if bits % 64 != 0 {
                words[bits / 64] &= (1 << (bits % 64)) - 1;
            }
        }
        for (output, (native, expr)) in checked(&input).into_iter().zip(&outputs).enumerate() {
            let extracted = expr.evaluate(&input);
            if native != extracted {
                return Err(AffineError {
                    path,
                    inputs: input,
                    output,
                    native,
                    extracted,
                });
            }
        }
    }
    Ok(outputs)
}
