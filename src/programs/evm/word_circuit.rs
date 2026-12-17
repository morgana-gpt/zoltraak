//! Operation-preserving Lean word netlists for the experimental chiplet path.
//!
//! This is a checked compiler/witness front end, not a proof verifier. Public
//! call descriptors must be bound to implemented chiplet protocols separately.
//! In particular, a pending dynamic window or wide integer product cannot be
//! silently turned into an unconstrained host predicate.
use crate::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    relations::{self, Add64Layout, AddExit},
    tiling::{ChipletId, ComponentImages, Invocation},
};
use crate::{Error, ErrorPath, ErrorType, K, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[path = "word_circuit/packed.rs"]
pub mod packed;

const MAX_WORDS: usize = 1 << 20;
const MAX_INSTRUCTIONS: usize = 1 << 20;
const MAX_VECTOR_WORDS: usize = 64;
const MAX_OPERAND_DEPTH: usize = 64;

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(
        ErrorPath::Description,
        ErrorType::MustNotHappen,
        detail.into(),
    )
}
fn witness_error(detail: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::MustNotHappen, detail.into())
}
fn mask(bits: u32) -> u64 {
    match bits {
        0 => 0,
        64 => u64::MAX,
        _ => (1u64 << bits) - 1,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Operand {
    Input {
        word: usize,
    },
    Result {
        word: usize,
    },
    Constant {
        value: u64,
    },
    Xor {
        left: Box<Operand>,
        right: Box<Operand>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Operation {
    Add {
        left: Operand,
        right: Operand,
        width: u32,
    },
    Subtract {
        left: Operand,
        right: Operand,
        width: u32,
    },
    UnsignedLess {
        left: Operand,
        right: Operand,
    },
    BitAnd {
        left: Operand,
        right: Operand,
    },
    Slice {
        value: Operand,
        first: u32,
        width: u32,
    },
    ShiftLeft {
        value: Operand,
        amount: u32,
    },
    ShiftRight {
        value: Operand,
        amount: u32,
    },
    Window {
        words: Vec<Operand>,
        first: Operand,
        width: u32,
    },
    AddChain {
        left: Vec<Operand>,
        right: Vec<Operand>,
        subtract: bool,
    },
    IntegerProduct {
        left: Operand,
        right: Operand,
        #[serde(rename = "leftWidth")]
        left_width: u32,
        #[serde(rename = "rightWidth")]
        right_width: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Instruction {
    pub operation: Operation,
    pub result_start: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Netlist {
    pub input_words: usize,
    pub instructions: Vec<Instruction>,
    pub outputs: Vec<Operand>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum PortWord {
    Input {
        word: usize,
    },
    Output {
        word: usize,
    },
    Constant {
        word: u64,
    },
    Select {
        selector: usize,
        yes: Box<PortWord>,
        no: Box<PortWord>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircuitCall {
    pub callee: String,
    pub arguments: Vec<PortWord>,
    pub results: Vec<PortWord>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedCircuit {
    pub schema_version: u32,
    pub name: String,
    pub circuit: Netlist,
    #[serde(default)]
    pub zero_inputs: Vec<usize>,
    #[serde(default)]
    pub zero_outputs: Vec<usize>,
    #[serde(default)]
    pub sends: Vec<Vec<PortWord>>,
    #[serde(default)]
    pub receives: Vec<Vec<PortWord>>,
    #[serde(default)]
    pub calls: Vec<CircuitCall>,
    #[serde(default)]
    pub returns: Option<usize>,
}

/// These are semantic family descriptors, not final numeric registry IDs.
/// ADD boundary metadata is public and must be authenticated with the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignatureDescriptor {
    FieldMul64,
    And64,
    AddCarry64(Add64Layout),
    NarrowMul21,
    PendingWindow { words: u16, width: u8 },
    PendingIntegerProduct { left_bits: u8, right_bits: u8 },
}
impl SignatureDescriptor {
    pub fn ports(&self) -> usize {
        match self {
            Self::FieldMul64
            | Self::And64
            | Self::NarrowMul21
            | Self::PendingIntegerProduct { .. } => 3,
            Self::AddCarry64(_) => 4,
            Self::PendingWindow { words, .. } => usize::from(*words) + 2,
        }
    }
    pub fn pending_proof_lowering(&self) -> bool {
        matches!(
            self,
            Self::PendingWindow { .. } | Self::PendingIntegerProduct { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipletCall {
    pub signature: SignatureDescriptor,
    pub ports: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
pub struct CompiledCall {
    pub callee: String,
    pub arguments: Vec<AffineWord>,
    pub results: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
enum Recipe {
    Add(AffineWord, AffineWord),
    Subtract(AffineWord, AffineWord),
    Slice(AffineWord, u32, u32),
    IntegerProduct(AffineWord, AffineWord),
    FieldProduct(AffineWord, AffineWord),
    Select(AffineWord, AffineWord, AffineWord),
}
#[derive(Clone, Debug)]
pub struct CompiledComponent {
    /// Retained exactly, including names, source instructions and port ABI.
    pub source: NamedCircuit,
    pub witness_words: usize,
    pub chiplets: Vec<ChipletCall>,
    pub outputs: Vec<AffineWord>,
    pub sends: Vec<Vec<AffineWord>>,
    pub receives: Vec<Vec<AffineWord>>,
    pub calls: Vec<CompiledCall>,
    recipes: Vec<Recipe>,
    source_results: usize,
}
#[derive(Clone, Debug)]
pub struct EvaluatedCall {
    pub callee: String,
    pub arguments: Vec<u64>,
    pub results: Vec<u64>,
}
#[derive(Clone, Debug)]
pub struct Execution {
    /// Inputs, source SSA results, then explicit compiler auxiliaries.
    pub frame: Vec<u64>,
    pub outputs: Vec<u64>,
    pub sends: Vec<Vec<u64>>,
    pub receives: Vec<Vec<u64>>,
    pub calls: Vec<EvaluatedCall>,
    pub admitted: bool,
}

fn constant(value: u64) -> AffineWord {
    AffineWord::new(value, [])
}
fn xor(left: &AffineWord, right: &AffineWord) -> AffineWord {
    AffineWord::new(
        left.constant ^ right.constant,
        left.terms.iter().chain(&right.terms).copied(),
    )
}
fn scale(expression: &AffineWord, coefficient: u64) -> AffineWord {
    AffineWord::new(
        (K(expression.constant) * K(coefficient)).0,
        expression.terms.iter().map(|term| WordTerm {
            column: term.column,
            coefficient: (K(term.coefficient) * K(coefficient)).0,
        }),
    )
}
fn evaluate(expression: &AffineWord, frame: &[u64]) -> Result<u64> {
    expression
        .terms
        .iter()
        .try_fold(expression.constant, |value, term| {
            let word = frame
                .get(term.column as usize)
                .ok_or_else(|| witness_error("word affine reference exceeds frame"))?;
            Ok(value ^ (K(term.coefficient) * K(*word)).0)
        })
}

fn read(operand: &Operand, inputs: &[u64], results: &[u64]) -> Result<u64> {
    Ok(match operand {
        Operand::Input { word } => *inputs
            .get(*word)
            .ok_or_else(|| witness_error("word netlist input reference"))?,
        Operand::Result { word } => *results
            .get(*word)
            .ok_or_else(|| witness_error("word netlist forward result reference"))?,
        Operand::Constant { value } => *value,
        Operand::Xor { left, right } => {
            read(left, inputs, results)? ^ read(right, inputs, results)?
        }
    })
}

fn window(words: &[u64], first: u64, width: u32) -> u64 {
    if first >= (words.len() as u64) * 64 {
        return 0;
    }
    let index = (first / 64) as usize;
    let shift = (first % 64) as u32;
    let low = words[index];
    let high = words.get(index + 1).copied().unwrap_or(0);
    (if shift == 0 {
        low
    } else {
        (low >> shift) | (high << (64 - shift))
    }) & mask(width)
}

impl Operation {
    fn result_count(&self) -> usize {
        match self {
            Self::AddChain { left, .. } => left.len(),
            _ => 1,
        }
    }
    fn operands(&self) -> Vec<&Operand> {
        match self {
            Self::Add { left, right, .. }
            | Self::Subtract { left, right, .. }
            | Self::UnsignedLess { left, right }
            | Self::BitAnd { left, right }
            | Self::IntegerProduct { left, right, .. } => vec![left, right],
            Self::Slice { value, .. }
            | Self::ShiftLeft { value, .. }
            | Self::ShiftRight { value, .. } => vec![value],
            Self::Window { words, first, .. } => words.iter().chain([first]).collect(),
            Self::AddChain { left, right, .. } => left.iter().chain(right).collect(),
        }
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::Add { width, .. } | Self::Subtract { width, .. } if !(1..=64).contains(width) => {
                return Err(invalid("word arithmetic width must be1..64"));
            }
            Self::Slice { first, width, .. } if *first > 64 || *width > 64 - first => {
                return Err(invalid("word slice exceeds its carrier"));
            }
            Self::Window { words, width, .. } if words.len() > MAX_VECTOR_WORDS || *width > 64 => {
                return Err(invalid("word window shape exceeds experimental bounds"));
            }
            Self::AddChain { left, right, .. }
                if left.is_empty()
                    || left.len() != right.len()
                    || left.len() > MAX_VECTOR_WORDS =>
            {
                return Err(invalid("word add chain shape"));
            }
            Self::IntegerProduct {
                left_width,
                right_width,
                ..
            } if *left_width == 0
                || *right_width == 0
                || *left_width > 64
                || *right_width > 64 - left_width =>
            {
                return Err(invalid("integer product operand/result widths"));
            }
            _ => {}
        }
        Ok(())
    }
    fn execute(&self, inputs: &[u64], results: &[u64]) -> Result<Vec<u64>> {
        let get = |operand: &Operand| read(operand, inputs, results);
        Ok(match self {
            Self::Add { left, right, width } => {
                vec![get(left)?.wrapping_add(get(right)?) & mask(*width)]
            }
            Self::Subtract { left, right, width } => {
                vec![get(left)?.wrapping_sub(get(right)?) & mask(*width)]
            }
            Self::UnsignedLess { left, right } => vec![u64::from(get(left)? < get(right)?)],
            Self::BitAnd { left, right } => vec![get(left)? & get(right)?],
            Self::Slice {
                value,
                first,
                width,
            } => vec![if *width == 0 {
                0
            } else {
                (get(value)? >> first) & mask(*width)
            }],
            Self::ShiftLeft { value, amount } => {
                vec![get(value)?.checked_shl(*amount).unwrap_or(0)]
            }
            Self::ShiftRight { value, amount } => {
                vec![get(value)?.checked_shr(*amount).unwrap_or(0)]
            }
            Self::Window {
                words,
                first,
                width,
            } => {
                let words = words.iter().map(get).collect::<Result<Vec<_>>>()?;
                vec![window(&words, get(first)?, *width)]
            }
            Self::AddChain {
                left,
                right,
                subtract,
            } => {
                let mut carry = u128::from(*subtract);
                let mut out = Vec::with_capacity(left.len());
                for (left, right) in left.iter().zip(right) {
                    let a = get(left)?;
                    let b = get(right)?;
                    let sum = u128::from(a) + u128::from(if *subtract { !b } else { b }) + carry;
                    out.push(sum as u64);
                    carry = sum >> 64;
                }
                out
            }
            Self::IntegerProduct {
                left,
                right,
                left_width,
                right_width,
            } => {
                let (a, b) = (get(left)?, get(right)?);
                if a > mask(*left_width) || b > mask(*right_width) {
                    return Err(witness_error(
                        "integer product operand exceeds declared width",
                    ));
                }
                vec![(u128::from(a) * u128::from(b)) as u64]
            }
        })
    }
}

fn validate_operand(operand: &Operand, inputs: usize, results: usize, depth: usize) -> Result<()> {
    if depth > MAX_OPERAND_DEPTH {
        return Err(invalid("word affine operand nesting"));
    }
    match operand {
        Operand::Input { word } if *word >= inputs => return Err(invalid("word input reference")),
        Operand::Result { word } if *word >= results => {
            return Err(invalid("word result forward reference"));
        }
        Operand::Xor { left, right } => {
            validate_operand(left, inputs, results, depth + 1)?;
            validate_operand(right, inputs, results, depth + 1)?;
        }
        _ => {}
    }
    Ok(())
}
fn validate_pins(pins: &[usize], words: usize) -> Result<()> {
    let end = words
        .checked_mul(64)
        .ok_or_else(|| invalid("word zero-pin size overflow"))?;
    let mut used = BTreeSet::new();
    if pins.iter().any(|&pin| pin >= end || !used.insert(pin)) {
        return Err(invalid("word zero-pin reference or duplicate"));
    }
    Ok(())
}
fn pin_masks(pins: &[usize]) -> BTreeMap<usize, u64> {
    let mut masks = BTreeMap::new();
    for &pin in pins {
        *masks.entry(pin / 64).or_default() |= 1u64 << (pin % 64);
    }
    masks
}

#[derive(Clone)]
struct Expression {
    affine: AffineWord,
    maximum: u64,
}
impl Expression {
    fn constant(value: u64) -> Self {
        Self {
            affine: constant(value),
            maximum: value,
        }
    }
    fn minimum(&self) -> u64 {
        if self.affine.terms.is_empty() {
            self.affine.constant
        } else {
            0
        }
    }
    fn xor(&self, other: &Self) -> Self {
        let affine = xor(&self.affine, &other.affine);
        let maximum = if affine.terms.is_empty() {
            affine.constant
        } else if self.maximum == 0 {
            other.maximum
        } else if other.maximum == 0 {
            self.maximum
        } else {
            mask(64 - (self.maximum | other.maximum).leading_zeros())
        };
        Self { affine, maximum }
    }
}

struct Compiler {
    inputs: Vec<Expression>,
    results: Vec<Expression>,
    source_words: usize,
    recipes: Vec<Recipe>,
    chiplets: Vec<ChipletCall>,
}
impl Compiler {
    fn call(&mut self, signature: SignatureDescriptor, ports: Vec<AffineWord>) {
        debug_assert_eq!(signature.ports(), ports.len());
        self.chiplets.push(ChipletCall { signature, ports });
    }
    fn get(&self, operand: &Operand) -> Expression {
        match operand {
            Operand::Input { word } => self.inputs[*word].clone(),
            Operand::Result { word } => self.results[*word].clone(),
            Operand::Constant { value } => Expression::constant(*value),
            Operand::Xor { left, right } => self.get(left).xor(&self.get(right)),
        }
    }
    fn auxiliary(&mut self, recipe: Recipe, maximum: u64) -> Expression {
        let column = self.source_words + self.recipes.len();
        self.recipes.push(recipe);
        Expression {
            affine: AffineWord::column(column as u32),
            maximum,
        }
    }
    fn zero(&mut self, expression: &AffineWord, bits: u64) {
        self.call(
            SignatureDescriptor::And64,
            vec![expression.clone(), constant(bits), constant(0)],
        );
    }
    fn range(&mut self, expression: &Expression, bits: u32) {
        if expression.maximum > mask(bits) {
            self.zero(&expression.affine, !mask(bits));
        }
    }
    fn slice(&mut self, value: &Expression, result: &Expression, first: u32, width: u32) {
        if width == 0 {
            self.zero(&result.affine, u64::MAX);
            return;
        }
        // AND(a, mask, X^first*r). The fixed nonzero field coefficient is
        // injective; the actual masked polynomial has an unreduced quotient.
        self.call(
            SignatureDescriptor::And64,
            vec![
                value.affine.clone(),
                constant(mask(width) << first),
                scale(&result.affine, 1u64 << first),
            ],
        );
    }
    fn add(
        &mut self,
        a: &Expression,
        b: &Expression,
        sum: &Expression,
        initial: bool,
        exit: AddExit,
        next: AffineWord,
    ) {
        self.call(
            SignatureDescriptor::AddCarry64(Add64Layout {
                initial_carry: Some(initial),
                exit,
            }),
            vec![a.affine.clone(), b.affine.clone(), sum.affine.clone(), next],
        );
    }
    fn compile_operation(&mut self, operation: &Operation, output: &[Expression]) {
        let out = &output[0];
        match operation {
            Operation::Add { left, right, width } => {
                let (a, b) = (self.get(left), self.get(right));
                if *width == 64
                    || u128::from(a.maximum) + u128::from(b.maximum) <= u128::from(mask(*width))
                {
                    self.add(&a, &b, out, false, AddExit::Modular, constant(0));
                } else {
                    let wide =
                        self.auxiliary(Recipe::Add(a.affine.clone(), b.affine.clone()), u64::MAX);
                    self.add(&a, &b, &wide, false, AddExit::Modular, constant(0));
                    self.slice(&wide, out, 0, *width);
                }
            }
            Operation::Subtract { left, right, width } => {
                let (a, b) = (self.get(left), self.get(right));
                let complement = b.xor(&Expression::constant(u64::MAX));
                if *width == 64 || (a.minimum() >= b.maximum && a.maximum <= mask(*width)) {
                    self.add(&a, &complement, out, true, AddExit::Modular, constant(0));
                } else {
                    let wide = self.auxiliary(
                        Recipe::Subtract(a.affine.clone(), b.affine.clone()),
                        u64::MAX,
                    );
                    self.add(&a, &complement, &wide, true, AddExit::Modular, constant(0));
                    self.slice(&wide, out, 0, *width);
                }
            }
            Operation::UnsignedLess { left, right } => {
                let (a, b) = (self.get(left), self.get(right));
                let difference = self.auxiliary(
                    Recipe::Subtract(a.affine.clone(), b.affine.clone()),
                    u64::MAX,
                );
                self.add(
                    &a,
                    &b.xor(&Expression::constant(u64::MAX)),
                    &difference,
                    true,
                    AddExit::BindBoolean,
                    xor(&out.affine, &constant(1)),
                );
            }
            Operation::BitAnd { left, right } => self.call(
                SignatureDescriptor::And64,
                vec![
                    self.get(left).affine,
                    self.get(right).affine,
                    out.affine.clone(),
                ],
            ),
            Operation::Slice {
                value,
                first,
                width,
            } => self.slice(&self.get(value), out, *first, *width),
            Operation::ShiftRight { value, amount } => {
                if *amount >= 64 {
                    self.zero(&out.affine, u64::MAX);
                } else {
                    self.slice(&self.get(value), out, *amount, 64 - amount);
                }
            }
            Operation::ShiftLeft { value, amount } => {
                if *amount >= 64 {
                    self.zero(&out.affine, u64::MAX);
                } else {
                    let inverse = K(1u64 << amount).inv().0;
                    self.call(
                        SignatureDescriptor::And64,
                        vec![
                            self.get(value).affine,
                            constant(mask(64 - amount)),
                            scale(&out.affine, inverse),
                        ],
                    );
                }
            }
            Operation::AddChain {
                left,
                right,
                subtract,
            } => {
                for index in 0..left.len() {
                    let a = self.get(&left[index]);
                    let b = self
                        .get(&right[index])
                        .xor(&Expression::constant(if *subtract { u64::MAX } else { 0 }));
                    let (exit, next) = if index + 1 == left.len() {
                        (AddExit::Modular, constant(0))
                    } else {
                        let next_a = self.get(&left[index + 1]);
                        let next_b = self
                            .get(&right[index + 1])
                            .xor(&Expression::constant(if *subtract { u64::MAX } else { 0 }));
                        (
                            AddExit::Continue,
                            xor(
                                &xor(&next_a.affine, &next_b.affine),
                                &output[index + 1].affine,
                            ),
                        )
                    };
                    self.call(
                        SignatureDescriptor::AddCarry64(Add64Layout {
                            initial_carry: (index == 0).then_some(*subtract),
                            exit,
                        }),
                        vec![a.affine, b.affine, output[index].affine.clone(), next],
                    );
                }
            }
            Operation::IntegerProduct {
                left,
                right,
                left_width,
                right_width,
            } => {
                let (mut a, mut b) = (self.get(left), self.get(right));
                self.range(&a, *left_width);
                self.range(&b, *right_width);
                a.maximum = a.maximum.min(mask(*left_width));
                b.maximum = b.maximum.min(mask(*right_width));
                if a.maximum > mask(21) && b.maximum <= mask(21) {
                    std::mem::swap(&mut a, &mut b);
                }
                if a.maximum <= mask(21) && b.maximum <= mask(21) {
                    self.call(
                        SignatureDescriptor::NarrowMul21,
                        vec![a.affine, b.affine, out.affine.clone()],
                    );
                } else if a.maximum <= mask(21) && b.maximum <= mask(22) {
                    // d*s = 2*d*floor(s/2) + d*(s mod2). Only the first
                    // product is integer multiplication; the second is a
                    // canonical-bit selection, hence an F64 product.
                    let midpoint =
                        self.auxiliary(Recipe::Slice(b.affine.clone(), 1, 21), b.maximum >> 1);
                    self.slice(&b, &midpoint, 1, 21);
                    let parity = self.auxiliary(Recipe::Slice(b.affine.clone(), 0, 1), 1);
                    self.slice(&b, &parity, 0, 1);
                    let half = self.auxiliary(
                        Recipe::IntegerProduct(a.affine.clone(), midpoint.affine.clone()),
                        (u128::from(a.maximum) * u128::from(midpoint.maximum)) as u64,
                    );
                    self.call(
                        SignatureDescriptor::NarrowMul21,
                        vec![a.affine.clone(), midpoint.affine, half.affine.clone()],
                    );
                    let odd = self.auxiliary(
                        Recipe::FieldProduct(a.affine.clone(), parity.affine.clone()),
                        a.maximum,
                    );
                    self.call(
                        SignatureDescriptor::FieldMul64,
                        vec![a.affine, parity.affine, odd.affine.clone()],
                    );
                    let doubled = Expression {
                        affine: scale(&half.affine, 2),
                        maximum: half.maximum << 1,
                    };
                    self.add(&doubled, &odd, out, false, AddExit::Modular, constant(0));
                } else {
                    self.call(
                        SignatureDescriptor::PendingIntegerProduct {
                            left_bits: *left_width as u8,
                            right_bits: *right_width as u8,
                        },
                        vec![
                            self.get(left).affine,
                            self.get(right).affine,
                            out.affine.clone(),
                        ],
                    );
                }
            }
            Operation::Window {
                words,
                first,
                width,
            } => {
                let mut ports: Vec<_> = words.iter().map(|word| self.get(word).affine).collect();
                ports.extend([self.get(first).affine, out.affine.clone()]);
                self.call(
                    SignatureDescriptor::PendingWindow {
                        words: words.len() as u16,
                        width: *width as u8,
                    },
                    ports,
                );
            }
        }
    }

    fn output_bounds(&self, operation: &Operation) -> Vec<u64> {
        let get = |operand: &Operand| self.get(operand);
        vec![match operation {
            Operation::Add { left, right, width } => {
                let sum = u128::from(get(left).maximum) + u128::from(get(right).maximum);
                if sum <= u128::from(mask(*width)) {
                    sum as u64
                } else {
                    mask(*width)
                }
            }
            Operation::Subtract { left, right, width } => {
                let (a, b) = (get(left), get(right));
                if a.minimum() >= b.maximum && a.maximum <= mask(*width) {
                    a.maximum
                } else {
                    mask(*width)
                }
            }
            Operation::UnsignedLess { .. } => 1,
            Operation::BitAnd { left, right } => get(left).maximum.min(get(right).maximum),
            Operation::Slice {
                value,
                first,
                width,
            } => {
                if *width == 0 {
                    0
                } else {
                    (get(value).maximum >> first).min(mask(*width))
                }
            }
            Operation::ShiftRight { value, amount } => {
                get(value).maximum.checked_shr(*amount).unwrap_or(0)
            }
            Operation::ShiftLeft { value, amount } => {
                let maximum = get(value).maximum;
                if *amount >= 64 {
                    0
                } else if maximum <= mask(64 - amount) {
                    maximum << amount
                } else {
                    u64::MAX
                }
            }
            Operation::Window { width, .. } => mask(*width),
            Operation::IntegerProduct {
                left,
                right,
                left_width,
                right_width,
            } => {
                (u128::from(get(left).maximum.min(mask(*left_width)))
                    * u128::from(get(right).maximum.min(mask(*right_width)))) as u64
            }
            Operation::AddChain { left, .. } => return vec![u64::MAX; left.len()],
        }]
    }

    fn port(
        &mut self,
        port: &PortWord,
        outputs: &[Expression],
        depth: usize,
    ) -> Result<Expression> {
        if depth > MAX_OPERAND_DEPTH {
            return Err(invalid("resource port expression nesting"));
        }
        Ok(match port {
            PortWord::Input { word } => self
                .inputs
                .get(*word)
                .cloned()
                .ok_or_else(|| invalid("resource port input reference"))?,
            PortWord::Output { word } => outputs
                .get(*word)
                .cloned()
                .ok_or_else(|| invalid("resource port output reference"))?,
            PortWord::Constant { word } => Expression::constant(*word),
            PortWord::Select { selector, yes, no } => {
                let flag = outputs
                    .get(*selector)
                    .cloned()
                    .ok_or_else(|| invalid("resource port selector reference"))?;
                self.range(&flag, 1);
                let yes = self.port(yes, outputs, depth + 1)?;
                let no = self.port(no, outputs, depth + 1)?;
                if flag.affine.terms.is_empty() {
                    match flag.affine.constant {
                        0 => no,
                        1 => yes,
                        _ => return Err(invalid("constant resource selector is not Boolean")),
                    }
                } else {
                    let selected = self.auxiliary(
                        Recipe::Select(flag.affine.clone(), yes.affine.clone(), no.affine.clone()),
                        yes.maximum.max(no.maximum),
                    );
                    self.call(
                        SignatureDescriptor::FieldMul64,
                        vec![
                            flag.affine,
                            xor(&yes.affine, &no.affine),
                            xor(&selected.affine, &no.affine),
                        ],
                    );
                    selected
                }
            }
        })
    }

    fn tuple(&mut self, tuple: &[PortWord], outputs: &[Expression]) -> Result<Vec<AffineWord>> {
        if tuple.is_empty() || tuple.len() > 1024 {
            return Err(invalid("resource tuple shape"));
        }
        tuple
            .iter()
            .map(|port| Ok(self.port(port, outputs, 0)?.affine))
            .collect()
    }
}

impl NamedCircuit {
    pub fn return_words(&self) -> usize {
        self.returns.unwrap_or_else(|| {
            if self.sends.is_empty() && self.receives.is_empty() {
                self.circuit.outputs.len()
            } else {
                0
            }
        })
    }

    pub fn validate(&self) -> Result<usize> {
        if self.schema_version != 1 {
            return Err(invalid("unsupported word-netlist schema version"));
        }
        if self.name.is_empty()
            || self.name.len() > 1024
            || !self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err(invalid("word component name"));
        }
        let circuit = &self.circuit;
        if circuit.input_words == 0
            || circuit.input_words > MAX_WORDS
            || circuit.instructions.len() > MAX_INSTRUCTIONS
            || circuit.outputs.len() > MAX_WORDS
        {
            return Err(invalid("word component experimental size bound"));
        }
        let mut results = 0usize;
        for instruction in &circuit.instructions {
            if instruction.result_start != results {
                return Err(invalid("word SSA result offsets"));
            }
            instruction.operation.validate()?;
            for operand in instruction.operation.operands() {
                validate_operand(operand, circuit.input_words, results, 0)?;
            }
            results = results
                .checked_add(instruction.operation.result_count())
                .filter(|&count| count <= MAX_WORDS && count + circuit.input_words <= MAX_WORDS)
                .ok_or_else(|| invalid("word SSA result capacity"))?;
        }
        for output in &circuit.outputs {
            validate_operand(output, circuit.input_words, results, 0)?;
        }
        validate_pins(&self.zero_inputs, circuit.input_words)?;
        validate_pins(&self.zero_outputs, circuit.outputs.len())?;
        if self.return_words() > circuit.outputs.len() {
            return Err(invalid("word component return prefix"));
        }
        Ok(results)
    }

    /// Compile source operations to public word-affine call records. Pending
    /// protocol lowerings remain visible and prevent an execution-proof bind.
    fn compile(&self) -> Result<CompiledComponent> {
        let source_results = self.validate()?;
        let input_pins = pin_masks(&self.zero_inputs);
        let inputs: Vec<_> = (0..self.circuit.input_words)
            .map(|index| Expression {
                affine: AffineWord::column(index as u32),
                maximum: !input_pins.get(&index).copied().unwrap_or(0),
            })
            .collect();
        let mut compiler = Compiler {
            inputs,
            results: vec![],
            source_words: self.circuit.input_words + source_results,
            recipes: vec![],
            chiplets: vec![],
        };
        for (&word, &bits) in &input_pins {
            compiler.zero(&AffineWord::column(word as u32), bits);
        }
        for instruction in &self.circuit.instructions {
            let bounds = compiler.output_bounds(&instruction.operation);
            let output: Vec<_> = bounds
                .into_iter()
                .enumerate()
                .map(|(index, maximum)| Expression {
                    affine: AffineWord::column(
                        (self.circuit.input_words + instruction.result_start + index) as u32,
                    ),
                    maximum,
                })
                .collect();
            compiler.compile_operation(&instruction.operation, &output);
            compiler.results.extend(output);
        }
        let outputs: Vec<_> = self
            .circuit
            .outputs
            .iter()
            .map(|output| compiler.get(output))
            .collect();
        for (word, bits) in pin_masks(&self.zero_outputs) {
            compiler.zero(&outputs[word].affine, bits);
        }
        let sends = self
            .sends
            .iter()
            .map(|tuple| compiler.tuple(tuple, &outputs))
            .collect::<Result<_>>()?;
        let receives = self
            .receives
            .iter()
            .map(|tuple| compiler.tuple(tuple, &outputs))
            .collect::<Result<_>>()?;
        let mut calls = Vec::new();
        for call in &self.calls {
            if call.callee.is_empty() {
                return Err(invalid("empty word callee name"));
            }
            calls.push(CompiledCall {
                callee: call.callee.clone(),
                arguments: call
                    .arguments
                    .iter()
                    .map(|port| Ok(compiler.port(port, &outputs, 0)?.affine))
                    .collect::<Result<_>>()?,
                results: call
                    .results
                    .iter()
                    .map(|port| Ok(compiler.port(port, &outputs, 0)?.affine))
                    .collect::<Result<_>>()?,
            });
        }
        let witness_words = compiler
            .source_words
            .checked_add(compiler.recipes.len())
            .filter(|&words| words <= MAX_WORDS)
            .ok_or_else(|| invalid("word compiler auxiliary capacity"))?;
        Ok(CompiledComponent {
            source: self.clone(),
            witness_words,
            source_results,
            chiplets: compiler.chiplets,
            outputs: outputs.into_iter().map(|e| e.affine).collect(),
            sends,
            receives,
            calls,
            recipes: compiler.recipes,
        })
    }
}

/// Parse and compile a closed word-component directory, plus explicitly
/// registered external callees. Unknown names and wrong call arities reject.
pub fn compile_with_externals(
    json: &str,
    externals: &BTreeMap<String, (usize, usize)>,
) -> Result<Vec<CompiledComponent>> {
    let sources: Vec<NamedCircuit> = serde_json::from_str(json)
        .map_err(|error| invalid(format!("word component JSON: {error}")))?;
    if sources.is_empty() || sources.len() > 65536 {
        return Err(invalid("word component directory size"));
    }
    let mut directory = externals.clone();
    for source in &sources {
        source.validate()?;
        if directory
            .insert(
                source.name.clone(),
                (source.circuit.input_words, source.return_words()),
            )
            .is_some()
        {
            return Err(invalid("duplicate word component/callee name"));
        }
    }
    for source in &sources {
        for call in &source.calls {
            let &(inputs, outputs) = directory
                .get(&call.callee)
                .ok_or_else(|| invalid(format!("unknown word callee {}", call.callee)))?;
            if inputs != call.arguments.len() || outputs != call.results.len() {
                return Err(invalid("word callee argument/result arity"));
            }
        }
    }
    sources.iter().map(NamedCircuit::compile).collect()
}
pub fn compile(json: &str) -> Result<Vec<CompiledComponent>> {
    compile_with_externals(json, &BTreeMap::new())
}

fn evaluate_tuple(tuple: &[AffineWord], frame: &[u64]) -> Result<Vec<u64>> {
    tuple.iter().map(|word| evaluate(word, frame)).collect()
}
impl CompiledComponent {
    /// Every bit pin is also emitted as an AND call in the public circuit.
    /// This flag is a host-side admission report, not verifier acceptance.
    pub fn evaluate(&self, inputs: &[u64]) -> Result<Execution> {
        if inputs.len() != self.source.circuit.input_words {
            return Err(witness_error("word input frame arity"));
        }
        let mut results = Vec::with_capacity(self.source_results);
        for instruction in &self.source.circuit.instructions {
            if instruction.result_start != results.len() {
                return Err(witness_error("word SSA result frame layout"));
            }
            results.extend(instruction.operation.execute(inputs, &results)?);
        }
        let mut frame = inputs.to_vec();
        frame.extend(results);
        for recipe in &self.recipes {
            let value = match recipe {
                Recipe::Add(a, b) => evaluate(a, &frame)?.wrapping_add(evaluate(b, &frame)?),
                Recipe::Subtract(a, b) => evaluate(a, &frame)?.wrapping_sub(evaluate(b, &frame)?),
                Recipe::Slice(value, first, width) => {
                    (evaluate(value, &frame)? >> first) & mask(*width)
                }
                Recipe::IntegerProduct(a, b) => {
                    let product =
                        u128::from(evaluate(a, &frame)?) * u128::from(evaluate(b, &frame)?);
                    u64::try_from(product)
                        .map_err(|_| witness_error("compiler integer auxiliary overflow"))?
                }
                Recipe::FieldProduct(a, b) => (K(evaluate(a, &frame)?) * K(evaluate(b, &frame)?)).0,
                Recipe::Select(flag, yes, no) => match evaluate(flag, &frame)? {
                    0 => evaluate(no, &frame)?,
                    1 => evaluate(yes, &frame)?,
                    _ => {
                        return Err(witness_error(
                            "resource selector is not a canonical Boolean",
                        ));
                    }
                },
            };
            frame.push(value);
        }
        if frame.len() != self.witness_words {
            return Err(witness_error("compiled word frame arity"));
        }
        let outputs = evaluate_tuple(&self.outputs, &frame)?;
        let pins_hold = |words: &[u64], pins: &[usize]| {
            pins.iter()
                .all(|&pin| words[pin / 64] >> (pin % 64) & 1 == 0)
        };
        let admitted = pins_hold(inputs, &self.source.zero_inputs)
            && pins_hold(&outputs, &self.source.zero_outputs);
        let sends = self
            .sends
            .iter()
            .map(|tuple| evaluate_tuple(tuple, &frame))
            .collect::<Result<_>>()?;
        let receives = self
            .receives
            .iter()
            .map(|tuple| evaluate_tuple(tuple, &frame))
            .collect::<Result<_>>()?;
        let calls = self
            .calls
            .iter()
            .map(|call| {
                Ok(EvaluatedCall {
                    callee: call.callee.clone(),
                    arguments: evaluate_tuple(&call.arguments, &frame)?,
                    results: evaluate_tuple(&call.results, &frame)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Execution {
            frame,
            outputs,
            sends,
            receives,
            calls,
            admitted,
        })
    }

    pub fn generate(&self, inputs: &[u64]) -> Result<Execution> {
        let execution = self.evaluate(inputs)?;
        if !execution.admitted {
            return Err(witness_error("word component admission guard failed"));
        }
        if !self.check_native_relations(&execution.frame)? {
            return Err(witness_error(
                "generated word frame violates chiplet relation",
            ));
        }
        Ok(execution)
    }

    /// Diagnostic relation oracle only. Pending relations being true here
    /// never makes them eligible for an execution proof.
    pub fn check_native_relations(&self, frame: &[u64]) -> Result<bool> {
        if frame.len() != self.witness_words {
            return Err(witness_error("word frame arity"));
        }
        for call in &self.chiplets {
            if call.ports.len() != call.signature.ports() {
                return Err(invalid("chiplet descriptor arity"));
            }
            let ports = evaluate_tuple(&call.ports, frame)?;
            let holds = match call.signature {
                SignatureDescriptor::FieldMul64 => {
                    relations::field_mul64_holds(ports[0], ports[1], ports[2])
                }
                SignatureDescriptor::And64 => relations::and64_holds(ports[0], ports[1], ports[2]),
                SignatureDescriptor::AddCarry64(layout) => {
                    relations::add64_holds(ports[0], ports[1], ports[2], ports[3], layout)
                }
                SignatureDescriptor::NarrowMul21 => {
                    ports[0] <= mask(21)
                        && ports[1] <= mask(21)
                        && u128::from(ports[0]) * u128::from(ports[1]) == u128::from(ports[2])
                }
                SignatureDescriptor::PendingIntegerProduct {
                    left_bits,
                    right_bits,
                } => {
                    ports[0] <= mask(u32::from(left_bits))
                        && ports[1] <= mask(u32::from(right_bits))
                        && u128::from(ports[0]) * u128::from(ports[1]) == u128::from(ports[2])
                }
                SignatureDescriptor::PendingWindow { words, width } => {
                    let words = usize::from(words);
                    window(&ports[..words], ports[words], u32::from(width)) == ports[words + 1]
                }
            };
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Public call geometry only; the caller supplies and validates numeric
    /// IDs. Pending source-level relations always reject this binding step.
    pub fn images(
        &self,
        mut bind: impl FnMut(&SignatureDescriptor) -> Result<ChipletId>,
    ) -> Result<ComponentImages> {
        if let Some(call) = self
            .chiplets
            .iter()
            .find(|call| call.signature.pending_proof_lowering())
        {
            return Err(invalid(format!(
                "unsupported word proof lowering: {:?}",
                call.signature
            )));
        }
        let mut rows = Vec::new();
        let mut invocations = Vec::new();
        for call in &self.chiplets {
            let chiplet = bind(&call.signature)?;
            let first = rows.len();
            rows.extend(call.ports.iter().cloned());
            invocations.push(Invocation {
                chiplet,
                image_rows: (first..rows.len()).map(|row| row as u32).collect(),
            });
        }
        let matrix = ComponentMatrix {
            witness_words: self.witness_words as u32,
            rows,
        };
        matrix.validate()?;
        Ok(ComponentImages {
            matrix,
            invocations,
        })
    }

    /// Include this public description when authenticating the program. ADD
    /// carry policies must not be dropped when binding the fixed family ID.
    pub fn public_description(&self) -> serde_json::Value {
        serde_json::json!({"source":self.source,"witnessWords":self.witness_words,
            "chipletCalls":self.chiplets.iter().map(call_description).collect::<Vec<_>>(),
            "sends":self.sends,"receives":self.receives,
            "calls":self.calls.iter().map(|call| serde_json::json!({"callee":call.callee,
                "arguments":call.arguments,"results":call.results})).collect::<Vec<_>>()})
    }
}

fn call_description(call: &ChipletCall) -> serde_json::Value {
    use serde_json::json;
    let descriptor = match call.signature {
        SignatureDescriptor::FieldMul64 => json!({"family":"fieldMul64"}),
        SignatureDescriptor::And64 => json!({"family":"and64"}),
        SignatureDescriptor::NarrowMul21 => json!({"family":"narrowMul21"}),
        SignatureDescriptor::AddCarry64(layout) => json!({"family":"addCarry64",
            "initialCarry":layout.initial_carry,"exit":match layout.exit {
                AddExit::Continue=>"continue", AddExit::Modular=>"modular", AddExit::BindBoolean=>"bindBoolean"}}),
        SignatureDescriptor::PendingWindow { words, width } => {
            json!({"pending":"window","words":words,"width":width})
        }
        SignatureDescriptor::PendingIntegerProduct {
            left_bits,
            right_bits,
        } => json!({"pending":"integerProduct","leftBits":left_bits,"rightBits":right_bits}),
    };
    json!({"signature":descriptor,"ports":call.ports})
}
