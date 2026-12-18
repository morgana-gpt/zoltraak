//! Geometry of provided original-RCS frames, including generated callees/providers.
//!
//! Existing `Program::run[_with]` and message coordinators already collect visits.
//! This module exports the missing per-component support and Boolean row-filter
//! geometry. It creates no frames and proves no local, boundary or EVM semantics.
//! Call the existing validators when such a claim is needed. Retention scanning
//! is optional, outside proving timers, with only three u64 scratch words.
use crate::{Error, ErrorPath, Result};
use crate::description::{AffineBit, Component, FieldRow, Relation, WordSource, projection::Projection};
use serde::Serialize;
use std::collections::BTreeSet;

/// Same channel order as the ordinary sparse source compiler. Counts are before
/// canonical combination of duplicate entries and before transcript challenges.
pub const MATRIX_CHANNELS: [&str; 8] = ["A", "B", "C", "BitA", "BitB", "BitC", "Left", "Right"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan { CountsOnly, BooleanRetention }

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BooleanRetention {
    /// Whole rows retained by packed_rs64 because some A/B/C bit is nonzero.
    pub retained_rows: u64,
    /// Retained rows times ceil(visits/64), including their zero packs.
    pub retained_row_pack_capacity: u64,
    /// Packs whose A OR B OR C word is actually nonzero.
    pub nonzero_abc_packs: u64,
    pub nonzero_abc_lanes: u64,
    pub zero_packs_inside_retained_rows: u64,
    pub retained_live_lane_capacity: u64,
    pub retained_padding_lanes: u64,
    /// Observational Boolean failures only, not a full witness validator.
    pub violated_boolean_cells: u64,
}
#[derive(Clone, Debug, Serialize)]
pub struct ComponentGeometry {
    pub id: u32,
    pub name: String,
    pub visits: u64,
    pub source_words_per_visit: u64,
    pub source_words: u64,
    pub source_bits: u64,
    pub boolean_declared_rows: u64,
    pub boolean_channel_support_rows: [u64; 3],
    pub native_declared_rows: u64,
    pub native_channel_support_rows: [u64; 3],
    pub scalar_boolean_cells: u64,
    pub nominal_declared_row_packs: u64,
    pub nominal_processed_row_packs: u64,
    pub nominal_processed_padding_lanes: u64,
    pub source_matrix_entries_per_visit: [u64; 8],
    /// The dedicated Keccak receipt is omitted by SparseProgram.tensor and
    /// inserted as fixed support by its compiler. No donor internal map is here.
    pub implicit_keccak_receipt_entries_per_visit: u64,
    pub packet_slots_per_visit: [u64; 2],
    pub packet_words_per_visit: u64,
    pub keccak_permutations: u64,
    pub wide_integer_products: u64,
    pub boolean_retention: Option<BooleanRetention>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Totals {
    pub visits: u64,
    pub source_words: u64,
    pub source_bits: u64,
    pub scalar_boolean_cells: u64,
    pub nominal_declared_row_packs: u64,
    pub nominal_processed_row_packs: u64,
    pub nominal_processed_padding_lanes: u64,
    pub cold_processed_row_packs: u64,
    pub heavy_processed_row_packs: u64,
    pub source_matrix_entry_invocations: [u64; 8],
    pub implicit_keccak_receipt_entry_invocations: u64,
    pub packet_slot_invocations: [u64; 2],
    pub packet_word_invocations: u64,
    pub native_row_invocations: u64,
    pub keccak_permutations: u64,
    pub wide_integer_products: u64,
    pub boolean_retention: Option<BooleanRetention>,
}
#[derive(Clone, Debug, Serialize)]
pub struct FrameGeometry {
    pub schema_version: u32,
    pub source_protocol_version: u32,
    pub source_entry: u32,
    pub matrix_channels: [&'static str; 8],
    pub components: Vec<ComponentGeometry>,
    pub totals: Totals,
}

fn invalid(message: &'static str) -> Error {
    Error::new(ErrorPath::Witness, crate::ErrorType::MustNotHappen, message)
}
fn n(value: usize) -> Result<u64> { u64::try_from(value).map_err(|_| invalid("frame geometry size exceeds u64")) }
fn add(a: u64, b: u64) -> Result<u64> { a.checked_add(b).ok_or_else(|| invalid("frame geometry addition overflow")) }
fn mul(a: u64, b: u64) -> Result<u64> { a.checked_mul(b).ok_or_else(|| invalid("frame geometry multiplication overflow")) }
fn inc(a: &mut u64, b: u64) -> Result<()> { *a = add(*a, b)?; Ok(()) }
fn bit_support(rows: &[AffineBit]) -> Result<u64> {
    n(rows.iter().rposition(|row| row.constant || !row.terms.is_empty()).map_or(0, |i| i + 1))
}
fn field_support(rows: &[FieldRow], port: usize) -> Result<u64> {
    n(rows.iter().rposition(|row| row[port].constant != [0, 0]
        || row[port].terms.iter().any(|(_, coefficient)| *coefficient != [0, 0])).map_or(0, |i| i + 1))
}
fn packet_entries(component: &Component, value: &WordSource) -> Result<u64> {
    if let Relation::MixedR1cs { boolean_words, .. } = component.relation {
        // Reuse the exact whole-word/bit decomposition used by from_rcs.
        let projection = Projection::new(value);
        let mut count = 0u64;
        projection.terms(boolean_words, |i| i, |_, coefficient| count += u64::from(coefficient != 0));
        return add(count, u64::from(projection.constant != 0));
    }
    let native = matches!(component.relation, Relation::FieldR1cs { .. } | Relation::Mul256);
    match value {
        WordSource::Constant(value) => Ok(u64::from(*value != 0)),
        WordSource::Witness(_) => Ok(if native { 1 } else { 64 }),
        WordSource::Affine(rows) => {
            if native { return Err(invalid("bitwise tuple map on a native word component")); }
            let mut count = 0;
            for row in rows { inc(&mut count, n(row.terms.len())?)?; }
            add(count, u64::from(rows.iter().any(|row| row.constant)))
        }
    }
}
fn matrix_counts(component: &Component) -> Result<([u64; 8], u64)> {
    let mut out = [0; 8];
    if let Some(layer) = component.local_r1cs() {
        for (port, forms) in [&layer.left, &layer.right, &layer.add].into_iter().enumerate() {
            for form in forms { inc(&mut out[3 + port], add(n(form.terms.len())?, u64::from(form.constant))?)?; }
        }
    }
    if let Relation::FieldR1cs { rows } | Relation::MixedR1cs { rows, .. } = &component.relation {
        for row in rows {
            for (port, form) in row.iter().enumerate() {
                inc(&mut out[port], add(u64::from(form.constant != [0, 0]),
                    n(form.terms.iter().filter(|(_, coefficient)| *coefficient != [0, 0]).count())?)?)?;
            }
        }
    }
    for (side, tuples) in [&component.left, &component.right].into_iter().enumerate() {
        for tuple in tuples { for word in tuple { inc(&mut out[6 + side], packet_entries(component, word)?)?; } }
    }
    if component.is_keccak() {
        // validate() admits only the fixed ordinary 50-word Keccak call ABI.
        let implicit = add(out[6], out[7])?;
        out[6] = 0; out[7] = 0;
        Ok((out, implicit))
    } else { Ok((out, 0)) }
}

#[derive(Clone)]
struct StaticGeometry { component: ComponentGeometry }
/// Prepare once for an immutable source. No source, witness or expanded matrix
/// is copied; only O(component count) counters and names are retained.
pub struct PreparedGeometry<'a> {
    source: &'a crate::Program,
    statics: Vec<StaticGeometry>,
}
impl<'a> PreparedGeometry<'a> {
    pub fn new(source: &'a crate::Program, names: &[String]) -> Result<Self> {
        source.validate()?;
        if names.len() != source.components.len() || names.iter().collect::<BTreeSet<_>>().len() != names.len() {
            return Err(invalid("frame geometry names do not match source components"));
        }
        let mut statics = Vec::with_capacity(names.len());
        for (id, (component, name)) in source.components.iter().zip(names).enumerate() {
            let (entries, implicit) = matrix_counts(component)?;
            let (declared, support) = match component.local_r1cs() {
                Some(layer) => (n(layer.left.len())?, [bit_support(&layer.left)?, bit_support(&layer.right)?, bit_support(&layer.add)?]),
                None => (0, [0; 3]),
            };
            let (native, native_support) = match &component.relation {
                Relation::FieldR1cs { rows } | Relation::MixedR1cs { rows, .. } =>
                    (n(rows.len())?, [field_support(rows, 0)?, field_support(rows, 1)?, field_support(rows, 2)?]),
                _ => (0, [0; 3]),
            };
            let mut packet_words = 0;
            for tuple in component.left.iter().chain(&component.right) { inc(&mut packet_words, n(tuple.len())?)?; }
            statics.push(StaticGeometry { component: ComponentGeometry {
                id: u32::try_from(id).map_err(|_| invalid("frame geometry component ID overflow"))?, name: name.clone(),
                visits: 0, source_words_per_visit: u64::from(component.witness_words), source_words: 0, source_bits: 0,
                boolean_declared_rows: declared, boolean_channel_support_rows: support,
                native_declared_rows: native, native_channel_support_rows: native_support,
                scalar_boolean_cells: 0, nominal_declared_row_packs: 0, nominal_processed_row_packs: 0,
                nominal_processed_padding_lanes: 0, source_matrix_entries_per_visit: entries,
                implicit_keccak_receipt_entries_per_visit: implicit,
                packet_slots_per_visit: [n(component.left.len())?, n(component.right.len())?],
                packet_words_per_visit: packet_words, keccak_permutations: 0, wide_integer_products: 0,
                boolean_retention: None,
            }});
        }
        Ok(Self { source, statics })
    }

    /// Counts every provided physical component frame, including helpers and
    /// provider jobs. This is not an opcode projection or validation stamp.
    /// Use the final merged message-plan frames, after replacement-key handling.
    pub fn collect(&self, frames: &[Vec<Vec<u64>>], scan: Scan) -> Result<FrameGeometry> {
        if frames.len() != self.source.components.len() { return Err(invalid("frame geometry directory length")); }
        let mut components = Vec::with_capacity(frames.len());
        let mut totals = Totals::default();
        if scan == Scan::BooleanRetention { totals.boolean_retention = Some(BooleanRetention::default()); }
        for ((source, rows), prepared) in self.source.components.iter().zip(frames).zip(&self.statics) {
            if rows.iter().any(|row| row.len() != source.witness_words as usize) { return Err(invalid("frame geometry physical frame width")); }
            let mut c = prepared.component.clone();
            c.visits = n(rows.len())?;
            let packs = c.visits.div_ceil(64);
            let processed = *c.boolean_channel_support_rows.iter().max().unwrap();
            c.source_words = mul(c.source_words_per_visit, c.visits)?;
            c.source_bits = mul(c.source_words, 64)?;
            c.scalar_boolean_cells = mul(c.boolean_declared_rows, c.visits)?;
            c.nominal_declared_row_packs = mul(c.boolean_declared_rows, packs)?;
            c.nominal_processed_row_packs = mul(processed, packs)?;
            c.nominal_processed_padding_lanes = mul(processed, mul(packs, 64)? - c.visits)?;
            if source.is_keccak() { c.keccak_permutations = c.visits; }
            if matches!(source.relation, Relation::Mul256) { c.wide_integer_products = c.visits; }
            if scan == Scan::BooleanRetention {
                c.boolean_retention = Some(scan_boolean(source, rows, processed as usize)?);
                sum_retention(totals.boolean_retention.as_mut().unwrap(), c.boolean_retention.as_ref().unwrap())?;
            }
            for (total, value) in [(&mut totals.visits, c.visits), (&mut totals.source_words, c.source_words),
                (&mut totals.source_bits, c.source_bits), (&mut totals.scalar_boolean_cells, c.scalar_boolean_cells),
                (&mut totals.nominal_declared_row_packs, c.nominal_declared_row_packs),
                (&mut totals.nominal_processed_row_packs, c.nominal_processed_row_packs),
                (&mut totals.nominal_processed_padding_lanes, c.nominal_processed_padding_lanes),
                (&mut totals.keccak_permutations, c.keccak_permutations), (&mut totals.wide_integer_products, c.wide_integer_products)] {
                inc(total, value)?;
            }
            if c.visits < 64 { inc(&mut totals.cold_processed_row_packs, c.nominal_processed_row_packs)?; }
            else { inc(&mut totals.heavy_processed_row_packs, c.nominal_processed_row_packs)?; }
            for channel in 0..8 { inc(&mut totals.source_matrix_entry_invocations[channel], mul(c.source_matrix_entries_per_visit[channel], c.visits)?)?; }
            inc(&mut totals.implicit_keccak_receipt_entry_invocations, mul(c.implicit_keccak_receipt_entries_per_visit, c.visits)?)?;
            for side in 0..2 { inc(&mut totals.packet_slot_invocations[side], mul(c.packet_slots_per_visit[side], c.visits)?)?; }
            inc(&mut totals.packet_word_invocations, mul(c.packet_words_per_visit, c.visits)?)?;
            inc(&mut totals.native_row_invocations, mul(c.native_declared_rows, c.visits)?)?;
            components.push(c);
        }
        Ok(FrameGeometry { schema_version: 1, source_protocol_version: self.source.version,
            source_entry: self.source.entry, matrix_channels: MATRIX_CHANNELS, components, totals })
    }
}
fn packed_bit(form: Option<&AffineBit>, rows: &[Vec<u64>]) -> u64 {
    let Some(form) = form else { return 0 };
    rows.iter().enumerate().fold(0, |word, (lane, frame)| word | (u64::from(super::validate::bit(form, frame)) << lane))
}
fn scan_boolean(source: &Component, rows: &[Vec<u64>], processed: usize) -> Result<BooleanRetention> {
    let mut out = BooleanRetention::default();
    let Some(layer) = source.local_r1cs() else { return Ok(out) };
    if rows.is_empty() { return Ok(out); }
    let visits = n(rows.len())?; let packs = visits.div_ceil(64);
    for row in 0..processed {
        let mut retained = false;
        for frames in rows.chunks(64) {
            let [a, b, c] = [&layer.left, &layer.right, &layer.add].map(|forms| packed_bit(forms.get(row), frames));
            let nonzero = a | b | c;
            if nonzero != 0 { retained = true; inc(&mut out.nonzero_abc_packs, 1)?; }
            inc(&mut out.nonzero_abc_lanes, u64::from(nonzero.count_ones()))?;
            inc(&mut out.violated_boolean_cells, u64::from(((a & b) ^ c).count_ones()))?;
        }
        if retained { inc(&mut out.retained_rows, 1)?; }
    }
    out.retained_row_pack_capacity = mul(out.retained_rows, packs)?;
    out.zero_packs_inside_retained_rows = out.retained_row_pack_capacity - out.nonzero_abc_packs;
    out.retained_live_lane_capacity = mul(out.retained_rows, visits)?;
    out.retained_padding_lanes = mul(out.retained_rows, mul(packs, 64)? - visits)?;
    Ok(out)
}
fn sum_retention(a: &mut BooleanRetention, b: &BooleanRetention) -> Result<()> {
    for (a, b) in [(&mut a.retained_rows, b.retained_rows), (&mut a.retained_row_pack_capacity, b.retained_row_pack_capacity),
        (&mut a.nonzero_abc_packs, b.nonzero_abc_packs), (&mut a.nonzero_abc_lanes, b.nonzero_abc_lanes),
        (&mut a.zero_packs_inside_retained_rows, b.zero_packs_inside_retained_rows),
        (&mut a.retained_live_lane_capacity, b.retained_live_lane_capacity), (&mut a.retained_padding_lanes, b.retained_padding_lanes),
        (&mut a.violated_boolean_cells, b.violated_boolean_cells)] { inc(a, b)?; }
    Ok(())
}
