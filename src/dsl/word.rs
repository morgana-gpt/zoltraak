//! Canonical schema-v2 word DSL for the experimental chiplet protocol.
//!
//! Source authors name words and operations. Affine expressions use genuine
//! F64 coefficients; integer arithmetic and field multiplication are distinct.
//! Every instruction result is an explicit primary word. Assertions introduce
//! constraints without allocating hidden Boolean or carry-vector witnesses.
//! Discarded carries and inverse/comparison auxiliaries use unnamed words;
//! source_trace projects them away and source expressions cannot refer to them.
#[cfg(not(feature = "prover"))]
use crate::K as HostField;
use crate::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    relations,
    tiling::{ChipletId, ComponentImages, Invocation},
};
use crate::{Error, ErrorPath, ErrorType, Result};
#[cfg(feature = "prover")]
use primitives::field::F64 as HostField;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub mod accounts;
pub mod immutable_input;
pub mod kv;
pub mod link;
pub mod single_local;
pub mod single_tiling;

const MAX_WORDS: usize = 1 << 20;

fn invalid(message: impl Into<String>) -> Error {
    Error::new(
        ErrorPath::Description,
        ErrorType::MustNotHappen,
        message.into(),
    )
}
fn failed(message: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::MustNotHappen, message.into())
}
fn mask(bits: u32) -> u64 {
    match bits {
        0 => 0,
        64 => u64::MAX,
        _ => (1u64 << bits) - 1,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedWord {
    pub name: String,
    pub role: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    pub register: String,
    pub coefficient: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expr {
    pub constant: u64,
    /// Register names are strictly increasing; coefficients are nonzero.
    pub terms: Vec<Term>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaskKind {
    LowPrefix,
    LeftRetained,
}
impl MaskKind {
    fn value(self, amount: u64) -> u64 {
        if amount >= 64 {
            return 0;
        }
        mask(match self {
            Self::LowPrefix => amount as u32,
            Self::LeftRetained => 64 - amount as u32,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Operation {
    FieldMul {
        left: Expr,
        right: Expr,
    },
    And64 {
        left: Expr,
        right: Expr,
    },
    /// One canonical whole-word Boolean result, certified by two field products.
    IsZero64 {
        value: Expr,
    },
    /// Unsigned comparison of equally sized little-endian limb arrays. The
    /// result is a canonical whole-word Boolean; differences are unnamed.
    LessThan {
        left: Vec<Expr>,
        right: Vec<Expr>,
    },
    Add64 {
        left: Expr,
        right: Expr,
        #[serde(rename = "carryOut")]
        carry_out: Option<bool>,
    },
    Sub64 {
        left: Expr,
        right: Expr,
        #[serde(rename = "borrowOut")]
        borrow_out: Option<bool>,
    },
    AddChain {
        left: Vec<Expr>,
        right: Vec<Expr>,
        subtract: bool,
    },
    NarrowMul21 {
        left: Expr,
        right: Expr,
    },
    Mask64 {
        amount: Expr,
        kind: MaskKind,
    },
    Slice {
        value: Expr,
        first: u32,
        width: u32,
    },
    FixedShift {
        value: Expr,
        amount: u32,
        direction: Direction,
    },
    /// Three explicit results: [shifted word, mask, conjunction]. The
    /// lowering uses Mask64, And64 and FieldMul64, with no power register.
    Shift64 {
        value: Expr,
        amount: Expr,
        direction: Direction,
    },
    /// Share one mask across neighboring little-endian words. Results are
    /// [shifted words, mask, retained words, optional retained boundary fill].
    ShiftChain64 {
        values: Vec<Expr>,
        amount: Expr,
        direction: Direction,
        fill: Option<Expr>,
    },
    CodeByte {
        code: Vec<Expr>,
        index: Expr,
    },
    /// Twenty-five named output lanes; the compiler commits the midpoint as
    /// twenty-five unnamed auxiliaries for the specialized two-half protocol.
    KeccakF {
        input: Vec<Expr>,
    },
    /// Separate public BE word interface, with the same 75-port shape.
    /// Byte order is an operation/family key, never a witness argument.
    KeccakFBE {
        input: Vec<Expr>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instruction {
    pub results: Vec<NamedWord>,
    pub operation: Operation,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Assertion {
    And64 {
        left: Expr,
        right: Expr,
        product: Expr,
    },
    FieldMul {
        left: Expr,
        right: Expr,
        product: Expr,
    },
    Range {
        value: Expr,
        bits: u32,
    },
    Equal {
        left: Expr,
        right: Expr,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedOutput {
    pub name: String,
    pub role: String,
    pub value: Expr,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub callee: String,
    pub arguments: Vec<Expr>,
    pub results: Vec<Expr>,
}
/// Logical arguments of one callable relation. Several source conformations
/// may implement the same name. Private advice is not implicitly an argument.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Callable {
    pub name: String,
    pub arguments: Vec<Expr>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub schema_version: u32,
    pub name: String,
    pub inputs: Vec<NamedWord>,
    pub instructions: Vec<Instruction>,
    pub assertions: Vec<Assertion>,
    pub outputs: Vec<NamedOutput>,
    pub sends: Vec<Vec<Expr>>,
    pub receives: Vec<Vec<Expr>>,
    #[serde(default)]
    pub callable: Option<Callable>,
    pub calls: Vec<Call>,
    pub returns: Vec<Expr>,
}

/// No numeric IDs or old-expression compatibility cases live in this API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature {
    FieldMul64,
    And64,
    AddCarry64,
    NarrowMul21,
    Mask64(MaskKind),
    CodeByte64,
    KeccakF,
    KeccakFBE,
}
impl Signature {
    pub fn ports(&self) -> usize {
        match self {
            Self::AddCarry64 => 5,
            Self::Mask64(_) => 2,
            Self::CodeByte64 => 6,
            Self::KeccakF | Self::KeccakFBE => 75,
            _ => 3,
        }
    }

    /// The canonical runtime binds semantic operations to the fixed protocol
    /// registry. Same-arity families cannot be interchanged accidentally.
    pub fn builtin_id(&self) -> ChipletId {
        use crate::word_chiplets::protocol as fixed;
        match self {
            Self::FieldMul64 => fixed::FIELD_MUL,
            Self::And64 => fixed::BIT_AND,
            Self::AddCarry64 => fixed::ADD_CARRY,
            Self::NarrowMul21 => fixed::NARROW_MUL21,
            Self::Mask64(MaskKind::LowPrefix) => fixed::MASK_LOW_PREFIX,
            Self::Mask64(MaskKind::LeftRetained) => fixed::MASK_LEFT_RETAINED,
            Self::CodeByte64 => fixed::CODE_BYTE,
            Self::KeccakF => fixed::KECCAK_F,
            Self::KeccakFBE => fixed::KECCAK_F_BE,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipletCall {
    pub signature: Signature,
    pub ports: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
struct Recipe {
    operation: Operation,
    arguments: Vec<AffineWord>,
    result_start: usize,
    /// Physical columns with no source name or source-trace position.
    internal_words: Vec<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuxiliaryKind {
    DiscardedCarry,
    ZeroTestInverse,
    ComparisonDifference { limb: usize },
    KeccakMidpoint { lane: usize },
    KeccakMidpointBE { lane: usize },
}
#[derive(Clone, Debug)]
pub struct LayoutWord {
    /// None denotes an implementation auxiliary, never a source register.
    pub name: Option<String>,
    pub role: String,
    pub column: u32,
    pub auxiliary_kind: Option<AuxiliaryKind>,
}
#[derive(Clone, Debug)]
pub struct CompiledCall {
    pub callee: String,
    pub arguments: Vec<AffineWord>,
    pub results: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
pub struct CompiledCallable {
    pub name: String,
    pub arguments: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
pub struct Compiled {
    source: Source,
    layout: Vec<LayoutWord>,
    chiplets: Vec<ChipletCall>,
    recipes: Vec<Recipe>,
    outputs: Vec<AffineWord>,
    sends: Vec<Vec<AffineWord>>,
    receives: Vec<Vec<AffineWord>>,
    callable: Option<CompiledCallable>,
    calls: Vec<CompiledCall>,
    returns: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
pub struct EvaluatedCall {
    pub callee: String,
    pub arguments: Vec<u64>,
    pub results: Vec<u64>,
}
#[derive(Clone, Debug)]
pub struct Execution {
    pub frame: Vec<u64>,
    /// Named source inputs/results in declaration order; no implementation words.
    pub source_trace: Vec<u64>,
    pub outputs: Vec<u64>,
    pub sends: Vec<Vec<u64>>,
    pub receives: Vec<Vec<u64>>,
    pub calls: Vec<EvaluatedCall>,
    pub returns: Vec<u64>,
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
// Host witness arithmetic has the same field basis in both configurations.
// Prover builds use the existing native carry-less multiply/inverse kernels;
// verifier-only consumers retain the portable implementation.
#[inline]
fn field_multiply(left: u64, right: u64) -> u64 {
    (HostField(left) * HostField(right)).0
}
#[inline]
fn field_inverse(value: u64) -> u64 {
    HostField(value).inv().0
}
fn scale(value: &AffineWord, coefficient: u64) -> AffineWord {
    AffineWord::new(
        field_multiply(value.constant, coefficient),
        value.terms.iter().map(|term| WordTerm {
            column: term.column,
            coefficient: field_multiply(term.coefficient, coefficient),
        }),
    )
}
fn evaluate(value: &AffineWord, frame: &[u64]) -> Result<u64> {
    value.terms.iter().try_fold(value.constant, |sum, term| {
        let word = frame
            .get(term.column as usize)
            .ok_or_else(|| failed("word DSL frame reference"))?;
        Ok(sum ^ field_multiply(term.coefficient, *word))
    })
}
fn values(expressions: &[AffineWord], frame: &[u64]) -> Result<Vec<u64>> {
    expressions.iter().map(|e| evaluate(e, frame)).collect()
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
fn declare_register(
    word: &NamedWord,
    names: &mut BTreeMap<String, u32>,
    layout: &mut Vec<LayoutWord>,
) -> Result<u32> {
    if !valid_name(&word.name) || word.role.len() > 4096 || layout.len() >= MAX_WORDS {
        return Err(invalid("word DSL register declaration"));
    }
    let column = layout.len() as u32;
    if names.insert(word.name.clone(), column).is_some() {
        return Err(invalid("duplicate word DSL register"));
    }
    layout.push(LayoutWord {
        name: Some(word.name.clone()),
        role: word.role.clone(),
        column,
        auxiliary_kind: None,
    });
    Ok(column)
}
fn expression(expr: &Expr, names: &BTreeMap<String, u32>) -> Result<AffineWord> {
    let mut previous: Option<&str> = None;
    let mut terms = Vec::with_capacity(expr.terms.len());
    for term in &expr.terms {
        if term.coefficient == 0 || previous.is_some_and(|p| p >= term.register.as_str()) {
            return Err(invalid("word DSL affine terms are not canonical"));
        }
        let &column = names
            .get(&term.register)
            .ok_or_else(|| invalid(format!("unknown/forward word {}", term.register)))?;
        terms.push(WordTerm {
            column,
            coefficient: term.coefficient,
        });
        previous = Some(&term.register);
    }
    Ok(AffineWord::new(expr.constant, terms))
}

impl Operation {
    fn arguments(&self) -> Vec<&Expr> {
        match self {
            Self::FieldMul { left, right }
            | Self::And64 { left, right }
            | Self::Add64 { left, right, .. }
            | Self::Sub64 { left, right, .. }
            | Self::NarrowMul21 { left, right } => vec![left, right],
            Self::AddChain { left, right, .. } | Self::LessThan { left, right } => {
                left.iter().chain(right).collect()
            }
            Self::Slice { value, .. }
            | Self::FixedShift { value, .. }
            | Self::IsZero64 { value } => {
                vec![value]
            }
            Self::Mask64 { amount, .. } => vec![amount],
            Self::Shift64 { value, amount, .. } => vec![value, amount],
            Self::ShiftChain64 {
                values,
                amount,
                fill,
                ..
            } => values.iter().chain([amount]).chain(fill.iter()).collect(),
            Self::CodeByte { code, index } => code.iter().chain([index]).collect(),
            Self::KeccakF { input } | Self::KeccakFBE { input } => input.iter().collect(),
        }
    }
    fn result_count(&self) -> usize {
        match self {
            Self::AddChain { left, .. } => left.len(),
            Self::KeccakF { .. } | Self::KeccakFBE { .. } => 25,
            Self::Shift64 { .. } => 3,
            Self::ShiftChain64 { values, fill, .. } => {
                2 * values.len() + 1 + usize::from(fill.is_some())
            }
            _ => 1,
        }
    }
    fn needs_internal_carry(&self) -> bool {
        matches!(
            self,
            Self::Add64 {
                carry_out: None,
                ..
            } | Self::Sub64 {
                borrow_out: None,
                ..
            } | Self::AddChain { .. }
        )
    }
    fn discarded_carry(&self, arguments: &[u64], results: &[u64]) -> Option<u64> {
        let (a, b, sum) = match self {
            Self::Add64 {
                carry_out: None, ..
            } => (arguments[0], arguments[1], results[0]),
            Self::Sub64 {
                borrow_out: None, ..
            } => (arguments[0], !arguments[1], results[0]),
            Self::AddChain { left, subtract, .. } => {
                let n = left.len();
                (
                    arguments[n - 1],
                    if *subtract {
                        !arguments[2 * n - 1]
                    } else {
                        arguments[2 * n - 1]
                    },
                    results[n - 1],
                )
            }
            _ => return None,
        };
        let incoming = a ^ b ^ sum;
        Some((((a ^ incoming) & (b ^ incoming)) ^ incoming) >> 63)
    }
    fn internal_roles(&self) -> Vec<(AuxiliaryKind, String)> {
        if self.needs_internal_carry() {
            return vec![(
                AuxiliaryKind::DiscardedCarry,
                "Discarded modular carry; only bit zero is constrained".to_owned(),
            )];
        }
        match self {
            Self::IsZero64 { .. } => vec![(
                AuxiliaryKind::ZeroTestInverse,
                "Field inverse used to certify a zero test".to_owned(),
            )],
            Self::LessThan { left, .. } => (0..left.len())
                .map(|i| {
                    (
                        AuxiliaryKind::ComparisonDifference { limb: i },
                        format!("Difference limb {i} used to certify unsigned comparison"),
                    )
                })
                .collect(),
            Self::KeccakF { .. } => (0..25)
                .map(|lane| {
                    (
                        AuxiliaryKind::KeccakMidpoint { lane },
                        format!("Keccak state after the first 12 rounds, lane {lane}"),
                    )
                })
                .collect(),
            Self::KeccakFBE { .. } => (0..25)
                .map(|lane| {
                    (
                        AuxiliaryKind::KeccakMidpointBE { lane },
                        format!("BE Keccak state after the first 12 native rounds, lane {lane}"),
                    )
                })
                .collect(),
            _ => vec![],
        }
    }
    fn internal_values(&self, arguments: &[u64], results: &[u64]) -> Vec<u64> {
        if let Some(carry) = self.discarded_carry(arguments, results) {
            return vec![carry];
        }
        match self {
            Self::IsZero64 { .. } => vec![if arguments[0] == 0 {
                0
            } else {
                field_inverse(arguments[0])
            }],
            Self::LessThan { left, .. } => {
                let limbs = left.len();
                let mut carry = 1u128;
                (0..limbs)
                    .map(|i| {
                        let difference =
                            arguments[i] as u128 + (!arguments[limbs + i]) as u128 + carry;
                        carry = difference >> 64;
                        difference as u64
                    })
                    .collect()
            }
            Self::KeccakF { .. } => crate::word_chiplets::keccak_state::half_states(
                arguments
                    .try_into()
                    .expect("validated 25-lane Keccak input"),
            )
            .0
            .to_vec(),
            Self::KeccakFBE { .. } => crate::word_chiplets::keccak_state::half_states_be(
                arguments
                    .try_into()
                    .expect("validated 25-lane BE Keccak input"),
            )
            .0
            .to_vec(),
            _ => vec![],
        }
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::AddChain { left, right, .. } | Self::LessThan { left, right }
                if left.is_empty() || left.len() != right.len() || left.len() > 64 =>
            {
                Err(invalid("word DSL add chain shape"))
            }
            Self::Slice { first, width, .. } if *first > 64 || *width > 64 - first => {
                Err(invalid("word DSL slice geometry"))
            }
            Self::CodeByte { code, .. } if code.len() != 4 => {
                Err(invalid("CodeByte requires four code words"))
            }
            Self::KeccakF { input } if input.len() != 25 => {
                Err(invalid("KeccakF requires 25 input lanes"))
            }
            Self::KeccakFBE { input } if input.len() != 25 => {
                Err(invalid("KeccakFBE requires 25 input lanes"))
            }
            Self::ShiftChain64 { values, .. } if values.is_empty() || values.len() > 64 => {
                Err(invalid("word shift chain requires 1..64 limbs"))
            }
            _ => Ok(()),
        }
    }
    fn execute(&self, a: &[u64]) -> Vec<u64> {
        vec![match self {
            Self::FieldMul { .. } => field_multiply(a[0], a[1]),
            Self::And64 { .. } => a[0] & a[1],
            Self::IsZero64 { .. } => u64::from(a[0] == 0),
            Self::LessThan { left, .. } => {
                let limbs = left.len();
                u64::from(a[..limbs].iter().rev().cmp(a[limbs..].iter().rev()).is_lt())
            }
            Self::Add64 { .. } => a[0].wrapping_add(a[1]),
            Self::Sub64 { .. } => a[0].wrapping_sub(a[1]),
            Self::AddChain { left, subtract, .. } => {
                let n = left.len();
                let mut carry = u128::from(*subtract);
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let sum = u128::from(a[i])
                        + u128::from(if *subtract { !a[n + i] } else { a[n + i] })
                        + carry;
                    out.push(sum as u64);
                    carry = sum >> 64;
                }
                return out;
            }
            Self::NarrowMul21 { .. } => (u128::from(a[0]) * u128::from(a[1])) as u64,
            Self::Mask64 { kind, .. } => kind.value(a[0]),
            Self::Slice { first, width, .. } => {
                if *width == 0 {
                    0
                } else {
                    (a[0] >> first) & mask(*width)
                }
            }
            Self::FixedShift {
                amount, direction, ..
            } => match direction {
                Direction::Left => a[0].checked_shl(*amount).unwrap_or(0),
                Direction::Right => a[0].checked_shr(*amount).unwrap_or(0),
            },
            Self::Shift64 { direction, .. } => {
                return execute_shift_chain(&a[..1], a[1], *direction, None);
            }
            Self::ShiftChain64 {
                values,
                direction,
                fill,
                ..
            } => {
                let limbs = values.len();
                return execute_shift_chain(
                    &a[..limbs],
                    a[limbs],
                    *direction,
                    fill.as_ref().map(|_| a[limbs + 1]),
                );
            }
            Self::CodeByte { .. } => {
                if a[4] >= 32 {
                    0
                } else {
                    (a[(a[4] / 8) as usize] >> (8 * (a[4] % 8))) & 255
                }
            }
            Self::KeccakF { .. } => {
                return crate::word_chiplets::keccak_state::half_states(
                    a.try_into().expect("validated 25-lane Keccak input"),
                )
                .1
                .to_vec();
            }
            Self::KeccakFBE { .. } => {
                return crate::word_chiplets::keccak_state::half_states_be(
                    a.try_into().expect("validated 25-lane BE Keccak input"),
                )
                .1
                .to_vec();
            }
        }]
    }

    fn execute_with_internal(&self, arguments: &[u64]) -> (Vec<u64>, Vec<u64>) {
        if matches!(self, Self::KeccakF { .. }) {
            let (midpoint, output) = crate::word_chiplets::keccak_state::half_states(
                arguments
                    .try_into()
                    .expect("validated 25-lane Keccak input"),
            );
            return (output.to_vec(), midpoint.to_vec());
        }
        if matches!(self, Self::KeccakFBE { .. }) {
            let (midpoint, output) = crate::word_chiplets::keccak_state::half_states_be(
                arguments
                    .try_into()
                    .expect("validated 25-lane BE Keccak input"),
            );
            return (output.to_vec(), midpoint.to_vec());
        }
        let results = self.execute(arguments);
        let internal = self.internal_values(arguments, &results);
        (results, internal)
    }
}

fn execute_shift_chain(
    values: &[u64],
    amount: u64,
    direction: Direction,
    fill: Option<u64>,
) -> Vec<u64> {
    let limbs = values.len();
    if amount >= 64 {
        return vec![0; 2 * limbs + 1 + usize::from(fill.is_some())];
    }
    let mask = match direction {
        Direction::Left => MaskKind::LeftRetained.value(amount),
        Direction::Right => MaskKind::LowPrefix.value(amount),
    };
    let mut result: Vec<_> = (0..limbs)
        .map(|i| {
            if amount == 0 {
                return values[i];
            }
            match direction {
                Direction::Left => {
                    (values[i] << amount)
                        | (if i > 0 {
                            values[i - 1]
                        } else {
                            fill.unwrap_or(0)
                        } >> (64 - amount))
                }
                Direction::Right => {
                    (values[i] >> amount)
                        | (if i + 1 < limbs {
                            values[i + 1]
                        } else {
                            fill.unwrap_or(0)
                        } << (64 - amount))
                }
            }
        })
        .collect();
    result.push(mask);
    result.extend(values.iter().map(|value| {
        value
            & match direction {
                Direction::Left => mask,
                Direction::Right => !mask,
            }
    }));
    if let Some(fill) = fill {
        result.push(
            fill & match direction {
                Direction::Left => !mask,
                Direction::Right => mask,
            },
        );
    }
    result
}

fn call(calls: &mut Vec<ChipletCall>, signature: Signature, ports: Vec<AffineWord>) {
    debug_assert_eq!(signature.ports(), ports.len());
    calls.push(ChipletCall { signature, ports });
}
fn zero(calls: &mut Vec<ChipletCall>, value: AffineWord) {
    call(
        calls,
        Signature::FieldMul64,
        vec![value, constant(1), constant(0)],
    );
}
fn boolean(calls: &mut Vec<ChipletCall>, flag: AffineWord) {
    call(
        calls,
        Signature::FieldMul64,
        vec![flag.clone(), xor(&flag, &constant(1)), constant(0)],
    );
}
fn add_chain(
    calls: &mut Vec<ChipletCall>,
    left: &[AffineWord],
    right: &[AffineWord],
    sum: &[AffineWord],
    subtract: bool,
    final_carry: AffineWord,
) {
    let right: Vec<_> = right
        .iter()
        .map(|word| xor(word, &constant(if subtract { u64::MAX } else { 0 })))
        .collect();
    for i in 0..left.len() {
        let incoming = xor(&xor(&left[i], &right[i]), &sum[i]);
        let residual = if i == 0 {
            xor(&incoming, &constant(u64::from(subtract)))
        } else {
            constant(0)
        };
        let outgoing = if i + 1 < left.len() {
            xor(&xor(&left[i + 1], &right[i + 1]), &sum[i + 1])
        } else {
            final_carry.clone()
        };
        call(
            calls,
            Signature::AddCarry64,
            vec![
                left[i].clone(),
                right[i].clone(),
                sum[i].clone(),
                outgoing,
                residual,
            ],
        );
    }
}
fn shift_chain(
    calls: &mut Vec<ChipletCall>,
    values: &[AffineWord],
    amount: AffineWord,
    direction: Direction,
    fill: Option<AffineWord>,
    out: &[AffineWord],
) {
    let limbs = values.len();
    let mask = &out[limbs];
    let retained = &out[limbs + 1..2 * limbs + 1];
    let (kind, retained_mask) = match direction {
        Direction::Left => (MaskKind::LeftRetained, mask.clone()),
        Direction::Right => (MaskKind::LowPrefix, xor(mask, &constant(u64::MAX))),
    };
    call(calls, Signature::Mask64(kind), vec![amount, mask.clone()]);
    for (value, retained) in values.iter().zip(retained) {
        call(
            calls,
            Signature::And64,
            vec![value.clone(), retained_mask.clone(), retained.clone()],
        );
    }
    let fill_part = if let Some(fill) = fill {
        let fill_mask = xor(&retained_mask, &constant(u64::MAX));
        let part = out[2 * limbs + 1].clone();
        call(calls, Signature::And64, vec![fill, fill_mask, part.clone()]);
        part
    } else {
        constant(0)
    };
    let power = xor(&constant(1), &scale(mask, 3));
    for i in 0..limbs {
        let target = match direction {
            Direction::Left => {
                let neighbor = if i > 0 {
                    xor(&values[i - 1], &retained[i - 1])
                } else {
                    fill_part.clone()
                };
                xor(&scale(&retained[i], 0x1b), &neighbor)
            }
            Direction::Right => {
                let neighbor = if i + 1 < limbs {
                    xor(&values[i + 1], &retained[i + 1])
                } else {
                    fill_part.clone()
                };
                xor(&retained[i], &scale(&neighbor, 0x1b))
            }
        };
        call(
            calls,
            Signature::FieldMul64,
            vec![power.clone(), out[i].clone(), target],
        );
    }
}
fn slice(
    calls: &mut Vec<ChipletCall>,
    value: AffineWord,
    result: AffineWord,
    first: u32,
    width: u32,
) {
    if width == 0 {
        zero(calls, result);
    } else {
        call(
            calls,
            Signature::And64,
            vec![
                value,
                constant(mask(width) << first),
                scale(&result, 1u64 << first),
            ],
        );
    }
}
fn compile_operation(
    operation: &Operation,
    a: &[AffineWord],
    out: &[AffineWord],
    internal: &[AffineWord],
    calls: &mut Vec<ChipletCall>,
) {
    match operation {
        Operation::FieldMul { .. } => call(
            calls,
            Signature::FieldMul64,
            vec![a[0].clone(), a[1].clone(), out[0].clone()],
        ),
        Operation::And64 { .. } => call(
            calls,
            Signature::And64,
            vec![a[0].clone(), a[1].clone(), out[0].clone()],
        ),
        Operation::IsZero64 { .. } => {
            call(
                calls,
                Signature::FieldMul64,
                vec![
                    a[0].clone(),
                    internal[0].clone(),
                    xor(&constant(1), &out[0]),
                ],
            );
            call(
                calls,
                Signature::FieldMul64,
                vec![a[0].clone(), out[0].clone(), constant(0)],
            );
        }
        Operation::LessThan { left, .. } => {
            let limbs = left.len();
            add_chain(
                calls,
                &a[..limbs],
                &a[limbs..],
                internal,
                true,
                xor(&constant(1), &out[0]),
            );
            boolean(calls, out[0].clone());
        }
        Operation::Add64 { carry_out, .. } => {
            let outgoing = carry_out
                .map(|carry| constant(u64::from(carry)))
                .or_else(|| internal.first().cloned())
                .expect("modular addition has an internal carry");
            let residual = xor(&xor(&a[0], &a[1]), &out[0]);
            call(
                calls,
                Signature::AddCarry64,
                vec![
                    a[0].clone(),
                    a[1].clone(),
                    out[0].clone(),
                    outgoing,
                    residual,
                ],
            );
        }
        Operation::Sub64 { borrow_out, .. } => {
            let right = xor(&a[1], &constant(u64::MAX));
            let outgoing = borrow_out
                .map(|borrow| constant(u64::from(!borrow)))
                .or_else(|| internal.first().cloned())
                .expect("modular subtraction has an internal carry");
            let incoming = xor(&xor(&a[0], &right), &out[0]);
            let residual = xor(&incoming, &constant(1));
            call(
                calls,
                Signature::AddCarry64,
                vec![a[0].clone(), right, out[0].clone(), outgoing, residual],
            );
        }
        Operation::AddChain { left, subtract, .. } => {
            let n = left.len();
            add_chain(calls, &a[..n], &a[n..], out, *subtract, internal[0].clone());
        }
        Operation::NarrowMul21 { .. } => call(
            calls,
            Signature::NarrowMul21,
            vec![a[0].clone(), a[1].clone(), out[0].clone()],
        ),
        Operation::Mask64 { kind, .. } => call(
            calls,
            Signature::Mask64(*kind),
            vec![a[0].clone(), out[0].clone()],
        ),
        Operation::Slice { first, width, .. } => {
            slice(calls, a[0].clone(), out[0].clone(), *first, *width)
        }
        Operation::FixedShift {
            amount, direction, ..
        } => {
            if *amount >= 64 {
                zero(calls, out[0].clone());
            } else {
                match direction {
                    Direction::Right => {
                        slice(calls, a[0].clone(), out[0].clone(), *amount, 64 - amount)
                    }
                    Direction::Left => call(
                        calls,
                        Signature::And64,
                        vec![
                            a[0].clone(),
                            constant(mask(64 - amount)),
                            scale(&out[0], field_inverse(1u64 << amount)),
                        ],
                    ),
                }
            }
        }
        Operation::Shift64 { direction, .. } => {
            shift_chain(calls, &a[..1], a[1].clone(), *direction, None, out);
        }
        Operation::ShiftChain64 {
            values,
            direction,
            fill,
            ..
        } => {
            let limbs = values.len();
            shift_chain(
                calls,
                &a[..limbs],
                a[limbs].clone(),
                *direction,
                fill.as_ref().map(|_| a[limbs + 1].clone()),
                out,
            );
        }
        Operation::CodeByte { .. } => {
            let mut ports = a.to_vec();
            ports.push(out[0].clone());
            call(calls, Signature::CodeByte64, ports);
        }
        Operation::KeccakF { .. } => {
            let ports = a.iter().chain(internal).chain(out).cloned().collect();
            call(calls, Signature::KeccakF, ports);
        }
        Operation::KeccakFBE { .. } => {
            let ports = a.iter().chain(internal).chain(out).cloned().collect();
            call(calls, Signature::KeccakFBE, ports);
        }
    }
}

impl Source {
    pub fn compile(&self) -> Result<Compiled> {
        if self.schema_version != 2 || !valid_name(&self.name) {
            return Err(invalid("word DSL schema/name"));
        }
        let mut names = BTreeMap::new();
        let mut layout = vec![];
        for input in &self.inputs {
            declare_register(input, &mut names, &mut layout)?;
        }
        let mut recipes = vec![];
        let mut chiplets = vec![];
        for instruction in &self.instructions {
            instruction.operation.validate()?;
            if instruction.results.len() != instruction.operation.result_count() {
                return Err(invalid("word DSL result arity"));
            }
            let arguments = instruction
                .operation
                .arguments()
                .into_iter()
                .map(|e| expression(e, &names))
                .collect::<Result<Vec<_>>>()?;
            let result_start = layout.len();
            let out = instruction
                .results
                .iter()
                .map(|word| {
                    Ok(AffineWord::column(declare_register(
                        word,
                        &mut names,
                        &mut layout,
                    )?))
                })
                .collect::<Result<Vec<_>>>()?;
            let mut internal_words = Vec::new();
            for (kind, role) in instruction.operation.internal_roles() {
                if layout.len() >= MAX_WORDS {
                    return Err(invalid("word DSL implementation words exceed frame limit"));
                }
                let column = layout.len() as u32;
                layout.push(LayoutWord {
                    name: None,
                    role,
                    column,
                    auxiliary_kind: Some(kind),
                });
                internal_words.push(column);
            }
            let internal: Vec<_> = internal_words
                .iter()
                .copied()
                .map(AffineWord::column)
                .collect();
            compile_operation(
                &instruction.operation,
                &arguments,
                &out,
                &internal,
                &mut chiplets,
            );
            recipes.push(Recipe {
                operation: instruction.operation.clone(),
                arguments,
                result_start,
                internal_words,
            });
        }
        if layout.is_empty() {
            return Err(invalid("word DSL requires a physical word"));
        }
        for assertion in &self.assertions {
            match assertion {
                Assertion::And64 {
                    left,
                    right,
                    product,
                } => call(
                    &mut chiplets,
                    Signature::And64,
                    vec![
                        expression(left, &names)?,
                        expression(right, &names)?,
                        expression(product, &names)?,
                    ],
                ),
                Assertion::FieldMul {
                    left,
                    right,
                    product,
                } => call(
                    &mut chiplets,
                    Signature::FieldMul64,
                    vec![
                        expression(left, &names)?,
                        expression(right, &names)?,
                        expression(product, &names)?,
                    ],
                ),
                Assertion::Range { value, bits } => {
                    if *bits > 64 {
                        return Err(invalid("word DSL range width"));
                    }
                    // Even a vacuous 64-bit range must contain a valid,
                    // canonical source expression rather than an unresolved
                    // name that disappears during lowering.
                    let value = expression(value, &names)?;
                    if *bits == 0 {
                        zero(&mut chiplets, value);
                    } else if *bits == 1 {
                        boolean(&mut chiplets, value);
                    } else if *bits < 64 {
                        call(
                            &mut chiplets,
                            Signature::And64,
                            vec![value, constant(!mask(*bits)), constant(0)],
                        );
                    }
                }
                Assertion::Equal { left, right } => zero(
                    &mut chiplets,
                    xor(&expression(left, &names)?, &expression(right, &names)?),
                ),
            }
        }
        let mut output_names = BTreeSet::new();
        let outputs = self
            .outputs
            .iter()
            .map(|output| {
                if !valid_name(&output.name)
                    || !output_names.insert(&output.name)
                    || output.role.len() > 4096
                {
                    return Err(invalid("word DSL output name/role"));
                }
                expression(&output.value, &names)
            })
            .collect::<Result<_>>()?;
        let tuple = |ports: &Vec<Expr>| -> Result<Vec<AffineWord>> {
            if ports.is_empty() || ports.len() > 1024 {
                return Err(invalid("word DSL resource tuple arity"));
            }
            ports.iter().map(|p| expression(p, &names)).collect()
        };
        let sends = self.sends.iter().map(tuple).collect::<Result<_>>()?;
        let receives = self.receives.iter().map(tuple).collect::<Result<_>>()?;
        let calls = self
            .calls
            .iter()
            .map(|source| {
                if !valid_name(&source.callee) {
                    return Err(invalid("word DSL callee name"));
                }
                Ok(CompiledCall {
                    callee: source.callee.clone(),
                    arguments: source
                        .arguments
                        .iter()
                        .map(|e| expression(e, &names))
                        .collect::<Result<_>>()?,
                    results: source
                        .results
                        .iter()
                        .map(|e| expression(e, &names))
                        .collect::<Result<_>>()?,
                })
            })
            .collect::<Result<_>>()?;
        let returns: Vec<AffineWord> = self
            .returns
            .iter()
            .map(|e| expression(e, &names))
            .collect::<Result<_>>()?;
        let callable = self
            .callable
            .as_ref()
            .map(|callable| {
                if !valid_name(&callable.name) || callable.arguments.len() + returns.len() > 1024 {
                    return Err(invalid("word DSL callable name/receipt arity"));
                }
                Ok(CompiledCallable {
                    name: callable.name.clone(),
                    arguments: callable
                        .arguments
                        .iter()
                        .map(|e| expression(e, &names))
                        .collect::<Result<_>>()?,
                })
            })
            .transpose()?;
        Ok(Compiled {
            source: self.clone(),
            layout,
            chiplets,
            recipes,
            outputs,
            sends,
            receives,
            callable,
            calls,
            returns,
        })
    }
}

pub fn compile_library(
    json: &str,
    externals: &BTreeMap<String, (usize, usize)>,
) -> Result<Vec<Compiled>> {
    let sources: Vec<Source> =
        serde_json::from_str(json).map_err(|e| invalid(format!("word DSL JSON: {e}")))?;
    if sources.is_empty() || sources.len() > 65536 {
        return Err(invalid("word DSL directory size"));
    }
    let mut directory = externals.clone();
    let mut source_names = BTreeSet::new();
    for source in &sources {
        if !source_names.insert(&source.name) {
            return Err(invalid("duplicate word DSL component"));
        }
        if let Some(callable) = &source.callable {
            let arity = (callable.arguments.len(), source.returns.len());
            if externals.contains_key(&callable.name) {
                return Err(invalid(
                    "word DSL callable has both external and local owners",
                ));
            }
            if let Some(previous) = directory.insert(callable.name.clone(), arity) {
                if previous != arity {
                    return Err(invalid("word DSL callable conformations disagree on arity"));
                }
            }
        }
    }
    for source in &sources {
        for call in &source.calls {
            if directory.get(&call.callee) != Some(&(call.arguments.len(), call.results.len())) {
                return Err(invalid("unknown word DSL callee or call arity"));
            }
        }
    }
    sources.iter().map(Source::compile).collect()
}

impl Compiled {
    pub fn source(&self) -> &Source {
        &self.source
    }
    pub fn layout(&self) -> &[LayoutWord] {
        &self.layout
    }
    pub fn chiplets(&self) -> &[ChipletCall] {
        &self.chiplets
    }
    pub fn witness_words(&self) -> usize {
        self.layout.len()
    }
    /// Project physical words to named source inputs/results only. Internal
    /// words are implementation witnesses, not semantic source results.
    pub fn source_trace(&self, frame: &[u64]) -> Result<Vec<u64>> {
        if frame.len() != self.witness_words() {
            return Err(failed("word DSL source-trace frame arity"));
        }
        Ok(self
            .layout
            .iter()
            .filter(|word| word.name.is_some())
            .map(|word| frame[word.column as usize])
            .collect())
    }
    pub fn sends(&self) -> &[Vec<AffineWord>] {
        &self.sends
    }
    pub fn receives(&self) -> &[Vec<AffineWord>] {
        &self.receives
    }
    pub fn evaluate(&self, inputs: &[u64]) -> Result<Execution> {
        if inputs.len() != self.source.inputs.len() {
            return Err(failed("word DSL input arity"));
        }
        let mut frame = inputs.to_vec();
        for recipe in &self.recipes {
            if frame.len() != recipe.result_start {
                return Err(failed("word DSL result layout"));
            }
            let arguments = values(&recipe.arguments, &frame)?;
            let (results, internal) = recipe.operation.execute_with_internal(&arguments);
            frame.extend(results);
            if internal.len() != recipe.internal_words.len() {
                return Err(failed("word DSL implementation result arity"));
            }
            for (&column, value) in recipe.internal_words.iter().zip(internal) {
                if column as usize != frame.len() {
                    return Err(failed("word DSL implementation word layout"));
                }
                frame.push(value);
            }
        }
        let outputs = values(&self.outputs, &frame)?;
        let sends = self
            .sends
            .iter()
            .map(|t| values(t, &frame))
            .collect::<Result<_>>()?;
        let receives = self
            .receives
            .iter()
            .map(|t| values(t, &frame))
            .collect::<Result<_>>()?;
        let calls = self
            .calls
            .iter()
            .map(|call| {
                Ok(EvaluatedCall {
                    callee: call.callee.clone(),
                    arguments: values(&call.arguments, &frame)?,
                    results: values(&call.results, &frame)?,
                })
            })
            .collect::<Result<_>>()?;
        let returns = values(&self.returns, &frame)?;
        let admitted = self.check_native_relations(&frame)?;
        Ok(Execution {
            source_trace: self.source_trace(&frame)?,
            frame,
            outputs,
            sends,
            receives,
            calls,
            returns,
            admitted,
        })
    }
    pub fn generate(&self, inputs: &[u64]) -> Result<Execution> {
        let execution = self.evaluate(inputs)?;
        if !execution.admitted {
            return Err(failed("word DSL chiplet constraint failed"));
        }
        Ok(execution)
    }
    /// Diagnostic local relation check; this is not a cryptographic verifier.
    pub fn check_native_relations(&self, frame: &[u64]) -> Result<bool> {
        if frame.len() != self.witness_words() {
            return Err(failed("word DSL frame arity"));
        }
        for call in &self.chiplets {
            let p = values(&call.ports, frame)?;
            let holds = match call.signature {
                Signature::FieldMul64 => field_multiply(p[0], p[1]) == p[2],
                Signature::And64 => relations::and64_holds(p[0], p[1], p[2]),
                Signature::AddCarry64 => {
                    relations::uniform_add64_holds([p[0], p[1], p[2], p[3], p[4]])
                }
                Signature::NarrowMul21 => {
                    p[0] < 1 << 21
                        && p[1] < 1 << 21
                        && u128::from(p[0]) * u128::from(p[1]) == u128::from(p[2])
                }
                Signature::Mask64(kind) => p[0] < 64 && p[1] == kind.value(p[0]),
                Signature::CodeByte64 => {
                    p[4] < 32
                        && p[5] < 256
                        && p[5] == (p[(p[4] / 8) as usize] >> (8 * (p[4] % 8))) & 255
                }
                Signature::KeccakF => crate::word_chiplets::keccak_state::relation_holds(&p),
                Signature::KeccakFBE => crate::word_chiplets::keccak_state::relation_holds_be(&p),
            };
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub fn images(&self) -> Result<ComponentImages> {
        self.images_with_backend(|signature| Ok(signature.builtin_id()))
    }

    /// Explicit extension hook for a separately justified custom backend.
    /// Ordinary callers should use images() and its fixed builtin registry.
    pub fn images_with_backend(
        &self,
        mut bind: impl FnMut(&Signature) -> Result<ChipletId>,
    ) -> Result<ComponentImages> {
        let mut rows = vec![];
        let mut invocations = vec![];
        for call in &self.chiplets {
            let chiplet = bind(&call.signature)?;
            let first = rows.len();
            rows.extend(call.ports.iter().cloned());
            invocations.push(Invocation {
                chiplet,
                image_rows: (first..rows.len()).map(|i| i as u32).collect(),
            });
        }
        let matrix = ComponentMatrix {
            witness_words: self.witness_words() as u32,
            rows,
        };
        matrix.validate()?;
        Ok(ComponentImages {
            matrix,
            invocations,
        })
    }
    pub fn public_description(&self) -> serde_json::Value {
        use serde_json::json;
        let calls: Vec<_> = self
            .chiplets
            .iter()
            .map(|call| {
                let signature = match call.signature {
                    Signature::FieldMul64 => json!({"family":"fieldMul64"}),
                    Signature::And64 => json!({"family":"and64"}),
                    Signature::NarrowMul21 => json!({"family":"narrowMul21"}),
                    Signature::CodeByte64 => json!({"family":"codeByte64"}),
                    Signature::KeccakF => json!({"family":"keccakF"}),
                    Signature::KeccakFBE => json!({"family":"keccakFBE"}),
                    Signature::Mask64(kind) => json!({"family":"mask64","kind":kind}),
                    Signature::AddCarry64 => json!({"family":"addCarry64"}),
                };
                json!({"signature":signature,"ports":call.ports})
            })
            .collect();
        json!({"source":self.source,"witnessWords":self.witness_words(),"chipletCalls":calls,
            "sends":self.sends,"receives":self.receives})
    }
}
