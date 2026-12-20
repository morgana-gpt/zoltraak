//! Build-time extraction of binary affine maps from native Rust helpers.
//! Each scalar is one lane, with bit zero least significant. Arrays and
//! tuples flatten recursively in declaration order. Constants occupy no lanes.
use super::E;
use std::{
    any::TypeId,
    collections::{HashMap, hash_map::RandomState},
    fmt,
    hash::BuildHasher,
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Scalar { ty: &'static str, bits: usize },
    Array(Box<Shape>, usize),
    Tuple(Vec<Shape>),
}

impl Shape {
    fn flatten(&self, widths: &mut Vec<usize>) {
        match self {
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
    Constant { ty: &'static str, value: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NativeFunction {
    pub path: &'static str,
    pub arguments: Vec<Argument>,
    pub output: Shape,
}

/// XOR a contiguous run of input bits into one output lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AffineTerm<S = usize> {
    pub source: S,
    pub src_offset: usize,
    pub dst_offset: usize,
    pub length: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffineExpr<S = usize, C = u128> {
    pub n: usize,
    pub constant: C,
    pub terms: Vec<AffineTerm<S>>,
}

fn mask(bits: usize) -> u128 {
    u128::MAX >> (128 - bits)
}

impl AffineExpr {
    fn evaluate(&self, inputs: &[u128]) -> u128 {
        self.terms.iter().fold(self.constant, |value, term| {
            let run = (inputs[term.source] >> term.src_offset) & mask(term.length);
            value ^ (run << term.dst_offset)
        })
    }
}

#[derive(Debug)]
pub enum AffineDefinition {
    Binary(BinaryDefinition),
    FieldScale(E),
}
impl AffineDefinition {
    pub fn as_binary(&self) -> Option<&BinaryDefinition> {
        match self {
            Self::Binary(b) => Some(b),
            Self::FieldScale(_) => None,
        }
    }
    pub fn evaluate(&self, inputs: &[u128]) -> Vec<u128> {
        match self {
            Self::Binary(b) => b.evaluate(inputs),
            Self::FieldScale(k) => {
                let &[v] = inputs else {
                    panic!("field scale needs one input")
                };
                let p = *k * E::new(v as u64, (v >> 64) as u64);
                vec![p.c0 as u128 | ((p.c1 as u128) << 64)]
            }
        }
    }
}
#[derive(Debug)]
pub struct BinaryDefinition {
    pub native: NativeFunction,
    /// Flattened input widths in bits.
    pub input_bits: Vec<usize>,
    pub outputs: Vec<AffineExpr>,
}

impl BinaryDefinition {
    /// Reference evaluation uses only the extracted terms.
    pub fn evaluate(&self, inputs: &[u128]) -> Vec<u128> {
        assert_eq!(inputs.len(), self.input_bits.len(), "affine input count");
        for (&v, &bits) in inputs.iter().zip(&self.input_bits) {
            assert_eq!(v & !mask(bits), 0, "affine input exceeds {bits} bits");
        }
        self.outputs
            .iter()
            .map(|expr| expr.evaluate(inputs))
            .collect()
    }
}

/// A concrete counterexample for debugging the native helper.
#[derive(Debug)]
pub struct AffineError {
    pub path: &'static str,
    pub inputs: Vec<u128>,
    pub output: usize,
    pub native: u128,
    pub extracted: u128,
}

impl fmt::Display for AffineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} failed affine validation for {:?} at output {} (native {}, extracted {})",
            self.path, self.inputs, self.output, self.native, self.extracted
        )
    }
}
impl std::error::Error for AffineError {}

/// Share one cache across the component declarations in a DSL build.
/// Rust type identity also distinguishes local helpers with identical names.
#[derive(Default)]
pub struct AffineCache {
    scales: HashMap<(u64, u64), Arc<AffineDefinition>>,
    definitions: HashMap<TypeId, HashMap<Vec<u128>, Arc<AffineDefinition>>>,
}

impl AffineCache {
    pub(super) fn scale(&mut self, k: E) -> Arc<AffineDefinition> {
        self.scales
            .entry((k.c0, k.c1))
            .or_insert_with(|| Arc::new(AffineDefinition::FieldScale(k)))
            .clone()
    }
    #[doc(hidden)]
    pub fn define<F: 'static>(
        &mut self,
        constants: &[u128],
        signature: impl FnOnce() -> NativeFunction,
        call: impl Fn(&[u128], &mut Vec<u128>),
    ) -> Result<Arc<AffineDefinition>, AffineError> {
        // The concrete Rust signature fixes all types. On a hit, borrow the
        // scalar key and skip both native probing and signature allocation.
        let specializations = self.definitions.entry(TypeId::of::<F>()).or_default();
        if let Some(existing) = specializations.get(constants) {
            return Ok(Arc::clone(existing));
        }
        let definition = Arc::new(AffineDefinition::Binary(extract(signature(), call)?));
        specializations.insert(constants.to_vec(), Arc::clone(&definition));
        Ok(definition)
    }
}

fn extract(
    native: NativeFunction,
    call: impl Fn(&[u128], &mut Vec<u128>),
) -> Result<BinaryDefinition, AffineError> {
    let mut input_bits = Vec::new();
    for arg in &native.arguments {
        if let Argument::Input(shape) = arg {
            shape.flatten(&mut input_bits);
        }
    }
    let mut widths = Vec::new();
    native.output.flatten(&mut widths);
    let mut input = vec![0; input_bits.len()];
    let mut values = Vec::with_capacity(widths.len());
    call(&input, &mut values);
    assert_eq!(values.len(), widths.len());
    let mut outputs: Vec<_> = widths
        .iter()
        .zip(&values)
        .map(|(&bits, &constant)| AffineExpr {
            n: bits.ilog2() as usize,
            constant,
            terms: Vec::new(),
        })
        .collect();

    // A run follows a diagonal of the binary matrix. Several diagonals
    // can be live at once, for example in x ^ (x << 1). Track the last
    // term on each diagonal without materializing a dense matrix.
    for (source, &bits) in input_bits.iter().enumerate() {
        let mut diagonals: Vec<_> = widths
            .iter()
            .map(|&w| vec![usize::MAX; bits + w - 1])
            .collect();
        for src in 0..bits {
            input[source] = 1u128 << src;
            values.clear();
            call(&input, &mut values);
            for ((out, &value), last) in outputs.iter_mut().zip(&values).zip(&mut diagonals) {
                let mut column = value ^ out.constant;
                while column != 0 {
                    let dst = column.trailing_zeros() as usize;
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
        input[source] = 0;
    }

    let definition = BinaryDefinition {
        native,
        input_bits,
        outputs,
    };
    // These are development checks, not a proof of affinity. The all-ones
    // probe catches common accidental products deterministically.
    let random = RandomState::new();
    for trial in 0..=32 {
        for (i, (v, &bits)) in input.iter_mut().zip(&definition.input_bits).enumerate() {
            let sample = if trial == 0 {
                u128::MAX
            } else {
                let lo = random.hash_one((trial, i, 0));
                let hi = random.hash_one((trial, i, 1));
                u128::from(lo) | (u128::from(hi) << 64)
            };
            *v = sample & mask(bits);
        }
        values.clear();
        call(&input, &mut values);
        for (output, (&actual, expr)) in values.iter().zip(&definition.outputs).enumerate() {
            let extracted = expr.evaluate(&input);
            if actual != extracted {
                return Err(AffineError {
                    path: definition.native.path,
                    inputs: input,
                    output,
                    native: actual,
                    extracted,
                });
            }
        }
    }
    Ok(definition)
}

/// Conversion used only while probing a native function. No codec or
/// callback is stored in the extracted definition.
#[doc(hidden)]
pub trait Value: Sized {
    const LANES: usize = 1;
    fn shape() -> Shape;
    fn read(inputs: &mut std::slice::Iter<'_, u128>) -> Self;
    fn write(self, outputs: &mut Vec<u128>);
}

macro_rules! integers {
    ($($ty:ty),*) => {$(
        impl Value for $ty {
            fn shape() -> Shape {
                Shape::Scalar {ty: stringify!($ty),bits: Self::BITS as usize}
            }
            fn read(inputs: &mut std::slice::Iter<'_, u128>) -> Self {
                *inputs.next().unwrap() as Self
            }
            fn write(self, outputs: &mut Vec<u128>) {
                outputs.push((self as u128) & mask(Self::BITS as usize));
            }
        }
    )*};
}
integers!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

impl Value for bool {
    fn shape() -> Shape {
        Shape::Scalar {
            ty: "bool",
            bits: 1,
        }
    }
    fn read(inputs: &mut std::slice::Iter<'_, u128>) -> Self {
        *inputs.next().unwrap() != 0
    }
    fn write(self, outputs: &mut Vec<u128>) {
        outputs.push(self as u128)
    }
}

impl<T: Value, const N: usize> Value for [T; N] {
    const LANES: usize = T::LANES * N;
    fn shape() -> Shape {
        Shape::Array(Box::new(T::shape()), N)
    }
    fn read(inputs: &mut std::slice::Iter<'_, u128>) -> Self {
        std::array::from_fn(|_| T::read(inputs))
    }
    fn write(self, outputs: &mut Vec<u128>) {
        for element in self {
            element.write(outputs)
        }
    }
}

macro_rules! tuples {
    () => {};
    ($head:ident $($tail:ident)*) => {
        impl<$head:Value, $($tail:Value),*> Value for ($head,$($tail,)*) {
            const LANES: usize = $head::LANES $(+ $tail::LANES)*;
            fn shape()->Shape {
                Shape::Tuple(vec![$head::shape(),$($tail::shape()),*])
            }
            fn read(inputs:&mut std::slice::Iter<'_,u128>)->Self {
                ($head::read(inputs),$($tail::read(inputs),)*)
            }
            #[allow(non_snake_case)]
            fn write(self,outputs:&mut Vec<u128>){
                let ($head,$($tail,)*) = self;
                $head.write(outputs);
                $($tail.write(outputs);)*
            }
        }
        tuples!($($tail)*);
    };
}
tuples!(A B C D E F G H I J K L);
