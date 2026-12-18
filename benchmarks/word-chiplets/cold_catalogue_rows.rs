//! Read-only row inventory for the preserved stock mixed-Rs64 adapter.
//!
//! Compile explicitly against the frozen e32ca14 RCS library. Current word-only
//! runtimes do not export single_local. This is a static descriptor inventory;
//! no witness generation, proof or timing is performed.
use rcs::{
    description::{FieldRow, Layer, Relation},
    dsl::word::{self, Signature, single_local},
};
use serde_json::json;
use std::collections::BTreeMap;

fn field_terms(rows: &[FieldRow]) -> usize {
    rows.iter()
        .flatten()
        .map(|form| form.terms.len() + usize::from(form.constant != [0, 0]))
        .sum()
}

fn boolean_summary(layer: &Layer) -> serde_json::Value {
    let nonlinear = layer
        .left
        .iter()
        .zip(&layer.right)
        .filter(|(a, b)| !a.terms.is_empty() && !b.terms.is_empty())
        .count();
    let terms = layer
        .left
        .iter()
        .chain(&layer.right)
        .chain(&layer.add)
        .map(|form| form.terms.len() + usize::from(form.constant))
        .sum::<usize>();
    json!({"actual_rows":layer.left.len(),"syntactic_nonlinear_rows":nonlinear,
        "other_rows":layer.left.len()-nonlinear,"affine_terms":terms,
        "per_component_power_of_two_reference":if layer.left.is_empty(){Some(0)}else{layer.left.len().checked_next_power_of_two()}})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("CATALOGUE_JSON OUTPUT_JSON".into());
    }
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let mut records = Vec::new();
    let mut actual_boolean_rows = 0usize;
    let mut native_field_rows = 0usize;
    let mut syntactic_nonlinear_rows = 0usize;
    let mut native_syntactic_nonlinear_rows = 0usize;
    let mut boolean_affine_terms = 0usize;
    let mut native_affine_terms = 0usize;
    let mut logical_reference_rows = 0usize;
    let mut ordinary = 0usize;
    let mut distinguished = 0usize;
    for (index, source) in sources.iter().enumerate() {
        match single_local::lower(source) {
            Ok(local) => {
                let empty = Layer::default();
                let (layer, fields) = match &local.component.relation {
                    Relation::R1cs { constraints } => (constraints, &[][..]),
                    Relation::MixedR1cs {
                        constraints, rows, ..
                    } => (constraints, rows.as_slice()),
                    Relation::FieldR1cs { rows } => (&empty, rows.as_slice()),
                    _ => {
                        return Err(
                            "ordinary lowering unexpectedly produced an accelerator relation"
                                .into(),
                        );
                    }
                };
                actual_boolean_rows += layer.left.len();
                syntactic_nonlinear_rows += layer
                    .left
                    .iter()
                    .zip(&layer.right)
                    .filter(|(a, b)| !a.terms.is_empty() && !b.terms.is_empty())
                    .count();
                native_field_rows += fields.len();
                let native_nonlinear = fields
                    .iter()
                    .filter(|row| !row[0].terms.is_empty() && !row[1].terms.is_empty())
                    .count();
                native_syntactic_nonlinear_rows += native_nonlinear;
                boolean_affine_terms += layer
                    .left
                    .iter()
                    .chain(&layer.right)
                    .chain(&layer.add)
                    .map(|form| form.terms.len() + usize::from(form.constant))
                    .sum::<usize>();
                native_affine_terms += field_terms(fields);
                logical_reference_rows += if layer.left.is_empty() {
                    0
                } else {
                    layer
                        .left
                        .len()
                        .checked_next_power_of_two()
                        .ok_or("row-domain overflow")?
                };
                ordinary += 1;
                records.push(json!({"index_in_input_catalogue":index,"name":source.source().name,
                    "status":"ordinary_stock_relation","source_words":source.witness_words(),
                    "backend_words":local.component.witness_words,"boolean_words":local.boolean_words(),
                    "backend_only_words":local.backend_auxiliary_projections.len(),
                    "boolean":boolean_summary(layer),"native_field_rows":fields.len(),
                    "native_syntactic_nonlinear_rows":native_nonlinear,
                    "other_native_rows":fields.len()-native_nonlinear,
                    "native_field_affine_terms_in_actual_bit_view":field_terms(fields),
                    "unused_helper_status":"not inferred from the unrelated legacy CSV"}));
            }
            Err(error) => {
                let accelerator = source.chiplets().iter().any(|call| {
                    matches!(call.signature, Signature::KeccakF | Signature::KeccakFBE)
                });
                if !accelerator {
                    return Err(error.into());
                }
                distinguished += 1;
                records.push(json!({"index_in_input_catalogue":index,"name":source.source().name,
                    "status":"distinguished_adapter_not_lowered","reason":error.to_string(),
                    "boolean_row_total_not_assigned":true,
                    "chiplet_signatures":source.chiplets().iter().map(|call|format!("{:?}",call.signature)).collect::<Vec<_>>()}));
            }
        }
    }
    let report = json!({"scope":"static rows for this exact catalogue under the preserved stock adapter; not current word-chiplet execution cost or a complete cold-once timing bound",
        "catalogue_argument":args[0],"source_count":sources.len(),"ordinary_lowered_sources":ordinary,
        "distinguished_sources_not_lowered":distinguished,"actual_ragged_boolean_rows":actual_boolean_rows,
        "syntactic_nonlinear_boolean_rows":syntactic_nonlinear_rows,
        "other_boolean_rows":actual_boolean_rows-syntactic_nonlinear_rows,
        "boolean_affine_terms":boolean_affine_terms,
        "native_field_rows":native_field_rows,
        "native_syntactic_nonlinear_rows":native_syntactic_nonlinear_rows,
        "other_native_rows":native_field_rows-native_syntactic_nonlinear_rows,
        "native_field_affine_terms_in_actual_bit_view":native_affine_terms,
        "sum_of_per_component_power_of_two_references":logical_reference_rows,
        "ordinary_subtotal_not_a_total_for_unsupported_bodies":true,
        "zero_pack_timing_not_an_upper_bound":true,"records":records});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
