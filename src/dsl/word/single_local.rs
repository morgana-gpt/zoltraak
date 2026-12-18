//! Canonical word DSL relations on one physical mixed R1CS frame.
//!
//! The legacy relation is a correctness bridge. The separate native word
//! rows retain an all-word view for a closing protocol that ring-switches
//! only Boolean images. No source variable is duplicated between the views.
use super::{AuxiliaryKind, Compiled, Signature, invalid};
use crate::{
    Component, E, K, Result,
    description::{AffineBit, FieldAffine, FieldRow, Layer, Relation, WordSource},
    word_chiplets::matrix::AffineWord,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct AuxiliaryProjection {
    pub original_column: u32,
    pub backend_column: u32,
    pub kind: AuxiliaryKind,
}

#[derive(Clone, Debug)]
pub struct LoweredLocal {
    /// Ports are filled by the program/resource bridge, never inferred here.
    pub component: Component,
    /// Full physical-word coordinates, before legacy prefix reconstruction.
    pub native_word_rows: Vec<FieldRow>,
    pub auxiliary_projections: Vec<AuxiliaryProjection>,
    original_to_backend: Vec<u32>,
    backend_to_original: Vec<Option<u32>>,
    boolean_words: u32,
}

fn direct_column(value: &AffineWord) -> Option<u32> {
    (value.constant == 0 && value.terms.len() == 1 && value.terms[0].coefficient == 1)
        .then(|| value.terms[0].column)
}
fn collect_words(value: &AffineWord, words: &mut BTreeSet<u32>, width: usize) -> Result<()> {
    for term in &value.terms {
        if term.column as usize >= width {
            return Err(invalid("single-local source column outside frame"));
        }
        if term.coefficient != 0 {
            words.insert(term.column);
        }
    }
    Ok(())
}
fn zero(form: &AffineBit) -> bool {
    !form.constant && form.terms.is_empty()
}
fn boolean_row(layer: &mut Layer, left: AffineBit, right: AffineBit, add: AffineBit) {
    if (zero(&left) || zero(&right)) && zero(&add) {
        return;
    }
    layer.left.push(left);
    layer.right.push(right);
    layer.add.push(add);
}
fn legacy_field(form: &FieldAffine, boolean_words: u32) -> FieldAffine {
    let mut terms = vec![];
    for &(column, coefficient) in &form.terms {
        if column < boolean_words {
            for bit in 0..64 {
                let value = E::new(coefficient[0], coefficient[1]) * K(1u64 << bit);
                terms.push((64 * column + bit, [value.c0, value.c1]));
            }
        } else {
            terms.push((64 * boolean_words + column - boolean_words, coefficient));
        }
    }
    terms.sort_unstable_by_key(|entry| entry.0);
    FieldAffine {
        constant: form.constant,
        terms,
    }
}

impl LoweredLocal {
    pub fn boolean_words(&self) -> u32 {
        self.boolean_words
    }
    pub fn original_to_backend(&self) -> &[u32] {
        &self.original_to_backend
    }
    pub fn backend_to_original(&self) -> &[Option<u32>] {
        &self.backend_to_original
    }

    pub fn project_frame(&self, frame: &[u64]) -> Result<Vec<u64>> {
        if frame.len() != self.original_to_backend.len() {
            return Err(invalid("single-local original frame width"));
        }
        self.backend_to_original
            .iter()
            .map(|column| {
                column
                    .map(|column| frame[column as usize])
                    .ok_or_else(|| invalid("single-local backend auxiliary has no generator"))
            })
            .collect()
    }
    pub fn restore_frame(&self, frame: &[u64]) -> Result<Vec<u64>> {
        if frame.len() != self.backend_to_original.len() {
            return Err(invalid("single-local backend frame width"));
        }
        Ok(self
            .original_to_backend
            .iter()
            .map(|&column| frame[column as usize])
            .collect())
    }
    /// This native view addresses every physical word, including words also
    /// projected into the Boolean prefix. It does not reconstruct 64 bits.
    pub fn native_word_affine(&self, value: &AffineWord) -> Result<FieldAffine> {
        let value = AffineWord::new(value.constant, value.terms.iter().copied());
        let mut terms = vec![];
        for term in value.terms {
            let column = *self
                .original_to_backend
                .get(term.column as usize)
                .ok_or_else(|| invalid("single-local native column outside frame"))?;
            terms.push((column, [term.coefficient, 0]));
        }
        terms.sort_unstable_by_key(|entry| entry.0);
        Ok(FieldAffine {
            constant: [value.constant, 0],
            terms,
        })
    }
    /// Expand a K-affine word map into its exact GF(2)-linear bit image.
    /// Multiplication by an arbitrary K coefficient is not a bit shift.
    fn bit_word(&self, value: &AffineWord) -> Result<Vec<AffineBit>> {
        let value = AffineWord::new(value.constant, value.terms.iter().copied());
        let mut bits: Vec<_> = (0..64)
            .map(|bit| AffineBit::constant(value.constant >> bit & 1 != 0))
            .collect();
        for term in value.terms {
            let column = *self
                .original_to_backend
                .get(term.column as usize)
                .ok_or_else(|| invalid("single-local Boolean column outside frame"))?;
            if column >= self.boolean_words {
                return Err(invalid("single-local bit image needs a promoted word"));
            }
            let mut basis = term.coefficient;
            for source_bit in 0..64u32 {
                let mut selected = basis;
                while selected != 0 {
                    let output_bit = selected.trailing_zeros() as usize;
                    bits[output_bit].terms.push(64 * column + source_bit);
                    selected &= selected - 1;
                }
                basis = (basis << 1) ^ ((0u64.wrapping_sub(basis >> 63)) & 0x1b);
            }
        }
        for bit in &mut bits {
            bit.terms.sort_unstable();
        }
        Ok(bits)
    }
    pub fn tuple_word(&self, value: &AffineWord) -> Result<WordSource> {
        let value = AffineWord::new(value.constant, value.terms.iter().copied());
        if value.terms.is_empty() {
            return Ok(WordSource::Constant(value.constant));
        }
        if let Some(column) = direct_column(&value) {
            return self
                .original_to_backend
                .get(column as usize)
                .copied()
                .map(WordSource::Witness)
                .ok_or_else(|| invalid("single-local tuple column outside frame"));
        }
        Ok(WordSource::Affine(self.bit_word(&value)?))
    }
}

/// First supported relation set: native field products, bitwise conjunction
/// and integer addition with derived carries. No schema-v1 fallback exists.
pub fn lower(compiled: &Compiled) -> Result<LoweredLocal> {
    let width = compiled.witness_words();
    if width == 0 || width > u32::MAX as usize / 64 {
        return Err(invalid("single-local physical frame width unsupported"));
    }
    let mut bit_words = BTreeSet::new();
    let mut native_rows = 0;
    for call in compiled.chiplets() {
        match call.signature {
            Signature::FieldMul64 => native_rows += 1,
            Signature::And64 | Signature::AddCarry64 => {
                for operand in &call.ports {
                    collect_words(operand, &mut bit_words, width)?;
                }
            }
            _ => {
                return Err(invalid(format!(
                    "single-local lowering not implemented for {:?}",
                    call.signature
                )));
            }
        }
    }
    // Legacy tuple expressions need bit access only for a nontrivial affine
    // map. Witness/constant words retain their direct packet representation.
    let interfaces = compiled
        .sends
        .iter()
        .chain(&compiled.receives)
        .flatten()
        .chain(
            compiled
                .callable
                .iter()
                .flat_map(|callable| &callable.arguments),
        )
        .chain(
            compiled
                .calls
                .iter()
                .flat_map(|call| call.arguments.iter().chain(&call.results)),
        )
        .chain(&compiled.returns)
        .chain(&compiled.outputs);
    for value in interfaces {
        if !value.terms.is_empty() && direct_column(value).is_none() {
            collect_words(value, &mut bit_words, width)?;
        }
    }
    // The legacy format has no empty native-row MixedR1cs relation. A purely
    // Boolean/port-only component uses its ordinary all-bit representation.
    if native_rows == 0 {
        bit_words.extend(0..width as u32);
    }
    let boolean_words = bit_words.len() as u32;
    let backend_to_original: Vec<_> = bit_words
        .iter()
        .copied()
        .chain((0..width as u32).filter(|column| !bit_words.contains(column)))
        .map(Some)
        .collect();
    let mut original_to_backend = vec![0; width];
    for (backend, &original) in backend_to_original.iter().enumerate() {
        original_to_backend[original.unwrap() as usize] = backend as u32;
    }
    let mut lowered = LoweredLocal {
        component: Component {
            subcircuits: vec![],
            witness_words: width as u32,
            relation: Relation::R1cs {
                constraints: Layer::default(),
            },
            left: vec![],
            right: vec![],
        },
        native_word_rows: vec![],
        auxiliary_projections: vec![],
        original_to_backend,
        backend_to_original,
        boolean_words,
    };
    lowered.auxiliary_projections = compiled
        .layout()
        .iter()
        .filter_map(|word| {
            word.auxiliary_kind.map(|kind| AuxiliaryProjection {
                original_column: word.column,
                backend_column: lowered.original_to_backend[word.column as usize],
                kind,
            })
        })
        .collect();
    let mut boolean = Layer::default();
    for call in compiled.chiplets() {
        match call.signature {
            Signature::FieldMul64 => lowered.native_word_rows.push([
                lowered.native_word_affine(&call.ports[0])?,
                lowered.native_word_affine(&call.ports[1])?,
                lowered.native_word_affine(&call.ports[2])?,
            ]),
            Signature::And64 => {
                let a = lowered.bit_word(&call.ports[0])?;
                let b = lowered.bit_word(&call.ports[1])?;
                let c = lowered.bit_word(&call.ports[2])?;
                for bit in 0..64 {
                    boolean_row(&mut boolean, a[bit].clone(), b[bit].clone(), c[bit].clone());
                }
            }
            Signature::AddCarry64 => {
                let raw = call
                    .ports
                    .iter()
                    .map(|word| lowered.bit_word(word))
                    .collect::<Result<Vec<_>>>()?;
                let carries: Vec<_> = (0..64)
                    .map(|bit| {
                        raw[0][bit]
                            .clone()
                            .xor(raw[1][bit].clone())
                            .xor(raw[2][bit].clone())
                    })
                    .collect();
                for bit in 0..64 {
                    let next = if bit < 63 {
                        carries[bit + 1].clone()
                    } else {
                        raw[3][0].clone()
                    };
                    boolean_row(
                        &mut boolean,
                        raw[1][bit].clone().xor(raw[2][bit].clone()),
                        raw[0][bit].clone().xor(raw[2][bit].clone()),
                        carries[bit].clone().xor(next),
                    );
                }
                boolean_row(
                    &mut boolean,
                    AffineBit::default(),
                    AffineBit::default(),
                    raw[4][0].clone(),
                );
            }
            _ => unreachable!("supported signatures checked before frame mapping"),
        }
    }
    lowered.component.relation = if lowered.native_word_rows.is_empty() {
        Relation::R1cs {
            constraints: boolean,
        }
    } else if boolean_words == 0 && boolean.left.is_empty() {
        Relation::FieldR1cs {
            rows: lowered.native_word_rows.clone(),
        }
    } else {
        Relation::MixedR1cs {
            boolean_words,
            constraints: boolean,
            rows: lowered
                .native_word_rows
                .iter()
                .map(|row| row.each_ref().map(|form| legacy_field(form, boolean_words)))
                .collect(),
        }
    };
    Ok(lowered)
}
