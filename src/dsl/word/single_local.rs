//! Canonical word DSL relations on one physical mixed R1CS frame.
//!
//! The legacy relation is a correctness bridge. The separate native word
//! rows retain an all-word view for a closing protocol that ring-switches
//! only Boolean images. No source variable is duplicated between the views.
use super::{AuxiliaryKind, Compiled, MaskKind, Signature, evaluate, invalid};
use crate::{
    Component, E, K, Result,
    description::{AffineBit, FieldAffine, FieldRow, Layer, Relation, WordSource},
    word_chiplets::matrix::AffineWord,
    word_chiplets::{boolean_gkr::LinearBits, narrow21::Narrow21Circuit},
};
use std::collections::BTreeSet;
use std::sync::Arc;

const NARROW_PRODUCT_BITS: usize = 896;
const NARROW_AUXILIARY_WORDS: usize = NARROW_PRODUCT_BITS / 64;

#[derive(Clone, Debug)]
pub struct AuxiliaryProjection {
    pub original_column: u32,
    pub backend_column: u32,
    pub kind: AuxiliaryKind,
}

#[derive(Clone, Debug)]
pub enum BackendAuxiliaryKind {
    /// Thirty bytes hold the nonterminal mux results. The last word's upper
    /// sixteen bits are unused, unconstrained and generated as zero.
    CodeByteMux { call_index: usize, packed_word: u8 },
    /// The 896 nonterminal nonlinear outputs occupy fourteen full words.
    Narrow21Product { call_index: usize, packed_word: u8 },
}
#[derive(Clone, Debug)]
pub struct BackendAuxiliaryProjection {
    pub backend_column: u32,
    pub kind: BackendAuxiliaryKind,
}
#[derive(Clone, Debug)]
struct CodeBytePlan {
    call_index: usize,
    first_word: u32,
    operands: Vec<AffineWord>,
}
#[derive(Clone, Debug)]
struct Narrow21Plan {
    call_index: usize,
    first_word: u32,
    operands: Vec<AffineWord>,
    circuit: Arc<Narrow21Circuit>,
}

#[derive(Clone, Debug)]
pub struct LoweredLocal {
    /// Ports are filled by the program/resource bridge, never inferred here.
    pub component: Component,
    /// Full physical-word coordinates, before legacy prefix reconstruction.
    pub native_word_rows: Vec<FieldRow>,
    pub auxiliary_projections: Vec<AuxiliaryProjection>,
    pub backend_auxiliary_projections: Vec<BackendAuxiliaryProjection>,
    original_to_backend: Vec<u32>,
    backend_to_original: Vec<Option<u32>>,
    boolean_words: u32,
    code_byte_plans: Vec<CodeBytePlan>,
    narrow21_plans: Vec<Narrow21Plan>,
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

fn mask_rows(
    lowered: &LoweredLocal,
    ports: &[AffineWord],
    kind: MaskKind,
    rows: &mut Layer,
) -> Result<()> {
    let amount = lowered.bit_word(&ports[0])?;
    let mask = lowered.bit_word(&ports[1])?;
    let mut current = match kind {
        MaskKind::LowPrefix => mask,
        MaskKind::LeftRetained => mask
            .into_iter()
            .rev()
            .map(|bit| bit.xor(AffineBit::constant(true)))
            .collect(),
    };
    for selector in (0..6).rev() {
        let half = current.len() / 2;
        let mut next = Vec::with_capacity(half);
        for position in 0..half {
            let low = current[position].clone();
            let high = current[half + position].clone();
            boolean_row(
                rows,
                amount[selector].clone(),
                low.clone().xor(high.clone()).xor(AffineBit::constant(true)),
                high.clone(),
            );
            next.push(low.xor(high).xor(amount[selector].clone()));
        }
        current = next;
    }
    boolean_row(
        rows,
        AffineBit::default(),
        AffineBit::default(),
        current[0].clone(),
    );
    for bit in &amount[6..] {
        boolean_row(
            rows,
            AffineBit::default(),
            AffineBit::default(),
            bit.clone(),
        );
    }
    Ok(())
}

fn code_byte_rows(
    lowered: &LoweredLocal,
    plan: &CodeBytePlan,
    ports: &[AffineWord],
    rows: &mut Layer,
) -> Result<()> {
    let mut current = ports[..4]
        .iter()
        .map(|word| lowered.bit_word(word))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let index = lowered.bit_word(&ports[4])?;
    let result = lowered.bit_word(&ports[5])?;
    let mut packed_bit = 0u32;
    for stage in 0..5 {
        let next_length = current.len() / 2;
        let mut next = Vec::with_capacity(next_length);
        for byte in 0..next_length / 8 {
            for bit in 0..8 {
                let output = if stage == 4 {
                    result[8 * byte + bit].clone()
                } else {
                    let output = AffineBit::wire(64 * plan.first_word + packed_bit);
                    packed_bit += 1;
                    output
                };
                let first = current[16 * byte + bit].clone();
                let second = current[16 * byte + 8 + bit].clone();
                boolean_row(
                    rows,
                    index[stage].clone(),
                    first.clone().xor(second),
                    first.xor(output.clone()),
                );
                next.push(output);
            }
        }
        current = next;
    }
    debug_assert_eq!(packed_bit, 240);
    for bit in &index[5..] {
        boolean_row(
            rows,
            AffineBit::default(),
            AffineBit::default(),
            bit.clone(),
        );
    }
    for bit in &result[8..] {
        boolean_row(
            rows,
            AffineBit::default(),
            AffineBit::default(),
            bit.clone(),
        );
    }
    Ok(())
}

fn narrow_form(form: &LinearBits, previous: &[AffineBit]) -> AffineBit {
    form.terms
        .iter()
        .fold(AffineBit::default(), |value, &index| {
            value.xor(previous[usize::from(index)].clone())
        })
}

fn narrow21_rows(
    lowered: &LoweredLocal,
    plan: &Narrow21Plan,
    ports: &[AffineWord],
    rows: &mut Layer,
) -> Result<()> {
    let raw = ports
        .iter()
        .map(|port| lowered.bit_word(port))
        .collect::<Result<Vec<_>>>()?;
    let mut previous: Vec<_> = raw[0][..21]
        .iter()
        .chain(&raw[1][..21])
        .chain(&raw[2][..42])
        .cloned()
        .collect();
    let mut packed_bit = 0u32;
    for (layer_index, layer) in plan.circuit.layers.iter().enumerate() {
        let terminal = layer_index + 1 == plan.circuit.layers.len();
        let mut next = Vec::with_capacity(layer.gates.len());
        for gate in &layer.gates {
            let left = narrow_form(&gate.left, &previous);
            let right = narrow_form(&gate.right, &previous);
            let linear = narrow_form(&gate.linear, &previous);
            if terminal {
                // The final layer contains residuals, not new witness outputs.
                boolean_row(rows, left, right, linear);
            } else if gate.left.terms.is_empty() || gate.right.terms.is_empty() {
                // Inline only affine paths; every nonlinear output is a cut.
                next.push(linear);
            } else {
                let output = AffineBit::wire(64 * plan.first_word + packed_bit);
                packed_bit += 1;
                boolean_row(rows, left, right, linear.xor(output.clone()));
                next.push(output);
            }
        }
        previous = next;
    }
    if packed_bit as usize != NARROW_PRODUCT_BITS {
        return Err(invalid("single-local narrow auxiliary shape mismatch"));
    }
    for (port, width) in raw.iter().zip([21, 21, 42]) {
        for bit in &port[width..] {
            boolean_row(
                rows,
                AffineBit::default(),
                AffineBit::default(),
                bit.clone(),
            );
        }
    }
    Ok(())
}

impl Narrow21Plan {
    fn generate(&self, original_frame: &[u64]) -> Result<[u64; NARROW_AUXILIARY_WORDS]> {
        let input = self
            .operands
            .iter()
            .map(|operand| evaluate(operand, original_frame))
            .collect::<Result<Vec<_>>>()?;
        let mut previous: Vec<_> = input
            .iter()
            .zip([21, 21, 42])
            .flat_map(|(&word, width)| (0..width).map(move |bit| word >> bit & 1 != 0))
            .collect();
        let mut words = [0u64; NARROW_AUXILIARY_WORDS];
        let mut packed_bit = 0;
        for layer in plan_nonterminal_layers(&self.circuit) {
            let value = |form: &LinearBits| {
                form.terms
                    .iter()
                    .fold(false, |value, &index| value ^ previous[usize::from(index)])
            };
            let mut next = Vec::with_capacity(layer.gates.len());
            for gate in &layer.gates {
                let output = (value(&gate.left) & value(&gate.right)) ^ value(&gate.linear);
                if !gate.left.terms.is_empty() && !gate.right.terms.is_empty() {
                    words[packed_bit / 64] |= u64::from(output) << (packed_bit % 64);
                    packed_bit += 1;
                }
                next.push(output);
            }
            previous = next;
        }
        if packed_bit != NARROW_PRODUCT_BITS {
            return Err(invalid("single-local narrow generation shape mismatch"));
        }
        Ok(words)
    }
}

fn plan_nonterminal_layers(
    circuit: &Narrow21Circuit,
) -> &[crate::word_chiplets::boolean_gkr::QuadraticLayer] {
    &circuit.layers[..circuit.layers.len() - 1]
}

impl CodeBytePlan {
    fn generate(&self, original_frame: &[u64]) -> Result<[u64; 4]> {
        let input = self
            .operands
            .iter()
            .map(|operand| evaluate(operand, original_frame))
            .collect::<Result<Vec<_>>>()?;
        let mut bytes = [0u8; 32];
        for (word, &value) in input[..4].iter().enumerate() {
            bytes[8 * word..8 * word + 8].copy_from_slice(&value.to_le_bytes());
        }
        let mut words = [0u64; 4];
        let mut live = 32;
        let mut packed_byte = 0;
        for stage in 0..4 {
            let selector = ((input[4] >> stage) & 1) as usize;
            live /= 2;
            for byte in 0..live {
                bytes[byte] = bytes[2 * byte + selector];
                words[packed_byte / 8] |= u64::from(bytes[byte]) << (8 * (packed_byte % 8));
                packed_byte += 1;
            }
        }
        debug_assert_eq!(packed_byte, 30);
        Ok(words)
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
        let mut projected = vec![0; self.backend_to_original.len()];
        for (backend, original) in self.backend_to_original.iter().enumerate() {
            if let Some(original) = original {
                projected[backend] = frame[*original as usize];
            }
        }
        for plan in &self.code_byte_plans {
            projected[plan.first_word as usize..plan.first_word as usize + 4]
                .copy_from_slice(&plan.generate(frame)?);
        }
        for plan in &self.narrow21_plans {
            projected[plan.first_word as usize..plan.first_word as usize + NARROW_AUXILIARY_WORDS]
                .copy_from_slice(&plan.generate(frame)?);
        }
        Ok(projected)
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

/// Native products, conjunction, integer carry conditions, prefix masks and
/// byte selection and bounded integer products. Accelerators fail explicitly;
/// there is no schema-v1 fallback.
pub fn lower(compiled: &Compiled) -> Result<LoweredLocal> {
    let width = compiled.witness_words();
    if width == 0 || width > u32::MAX as usize / 64 {
        return Err(invalid("single-local physical frame width unsupported"));
    }
    let mut bit_words = BTreeSet::new();
    let mut native_rows = 0;
    let mut code_byte_calls = vec![];
    let mut narrow21_calls = vec![];
    for (call_index, call) in compiled.chiplets().iter().enumerate() {
        match call.signature {
            Signature::FieldMul64 => native_rows += 1,
            Signature::And64
            | Signature::AddCarry64
            | Signature::Mask64(_)
            | Signature::CodeByte64
            | Signature::NarrowMul21 => {
                for operand in &call.ports {
                    collect_words(operand, &mut bit_words, width)?;
                }
                if call.signature == Signature::CodeByte64 {
                    code_byte_calls.push(call_index);
                } else if call.signature == Signature::NarrowMul21 {
                    narrow21_calls.push(call_index);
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
    let backend_width = width
        .checked_add(
            code_byte_calls
                .len()
                .checked_mul(4)
                .and_then(|code_words| {
                    narrow21_calls
                        .len()
                        .checked_mul(NARROW_AUXILIARY_WORDS)
                        .and_then(|narrow_words| code_words.checked_add(narrow_words))
                })
                .ok_or_else(|| invalid("single-local backend auxiliary width overflow"))?,
        )
        .ok_or_else(|| invalid("single-local backend frame width overflow"))?;
    if backend_width > u32::MAX as usize / 64 {
        return Err(invalid("single-local backend frame width unsupported"));
    }
    let mut backend_to_original: Vec<_> = bit_words.iter().copied().map(Some).collect();
    let mut code_byte_plans = vec![];
    let mut narrow21_plans = vec![];
    let mut backend_auxiliary_projections = vec![];
    for call_index in code_byte_calls {
        let first_word = backend_to_original.len() as u32;
        backend_to_original.extend([None; 4]);
        for packed_word in 0u8..4 {
            backend_auxiliary_projections.push(BackendAuxiliaryProjection {
                backend_column: first_word + u32::from(packed_word),
                kind: BackendAuxiliaryKind::CodeByteMux {
                    call_index,
                    packed_word,
                },
            });
        }
        code_byte_plans.push(CodeBytePlan {
            call_index,
            first_word,
            operands: compiled.chiplets()[call_index].ports[..5].to_vec(),
        });
    }
    if !narrow21_calls.is_empty() {
        let circuit = Arc::new(Narrow21Circuit::new());
        circuit.validate()?;
        let products: usize = plan_nonterminal_layers(&circuit)
            .iter()
            .map(|layer| layer.products())
            .sum();
        if products != NARROW_PRODUCT_BITS {
            return Err(invalid("single-local fixed narrow product count mismatch"));
        }
        for call_index in narrow21_calls {
            let first_word = backend_to_original.len() as u32;
            backend_to_original.extend([None; NARROW_AUXILIARY_WORDS]);
            for packed_word in 0..NARROW_AUXILIARY_WORDS {
                backend_auxiliary_projections.push(BackendAuxiliaryProjection {
                    backend_column: first_word + packed_word as u32,
                    kind: BackendAuxiliaryKind::Narrow21Product {
                        call_index,
                        packed_word: packed_word as u8,
                    },
                });
            }
            narrow21_plans.push(Narrow21Plan {
                call_index,
                first_word,
                operands: compiled.chiplets()[call_index].ports.to_vec(),
                circuit: circuit.clone(),
            });
        }
    }
    let boolean_words = backend_to_original.len() as u32;
    backend_to_original.extend(
        (0..width as u32)
            .filter(|column| !bit_words.contains(column))
            .map(Some),
    );
    let mut original_to_backend = vec![0; width];
    for (backend, &original) in backend_to_original.iter().enumerate() {
        if let Some(original) = original {
            original_to_backend[original as usize] = backend as u32;
        }
    }
    let mut lowered = LoweredLocal {
        component: Component {
            subcircuits: vec![],
            witness_words: backend_width as u32,
            relation: Relation::R1cs {
                constraints: Layer::default(),
            },
            left: vec![],
            right: vec![],
        },
        native_word_rows: vec![],
        auxiliary_projections: vec![],
        backend_auxiliary_projections,
        original_to_backend,
        backend_to_original,
        boolean_words,
        code_byte_plans,
        narrow21_plans,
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
    for (call_index, call) in compiled.chiplets().iter().enumerate() {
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
            Signature::Mask64(kind) => mask_rows(&lowered, &call.ports, kind, &mut boolean)?,
            Signature::CodeByte64 => {
                let plan = lowered
                    .code_byte_plans
                    .iter()
                    .find(|plan| plan.call_index == call_index)
                    .expect("CodeByte auxiliary plan was assigned before frame mapping");
                code_byte_rows(&lowered, plan, &call.ports, &mut boolean)?;
            }
            Signature::NarrowMul21 => {
                let plan = lowered
                    .narrow21_plans
                    .iter()
                    .find(|plan| plan.call_index == call_index)
                    .expect("Narrow21 auxiliary plan was assigned before frame mapping");
                narrow21_rows(&lowered, plan, &call.ports, &mut boolean)?;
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
