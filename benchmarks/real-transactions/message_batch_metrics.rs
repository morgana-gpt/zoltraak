//! Read-only geometry and diagnostic wall-span accounting for actual frames.
use rcs::programs::evm::visit_geometry::{ComponentGeometry, FrameGeometry};
use serde_json::{Value, json};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const IOP_ROOTS: [&str; 5] = [
    "Mul256 reduction",
    "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer",
    "Tiled universal contraction",
    "Initial tiling",
];
fn require(ok: bool, reason: &str) -> Outcome<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}
fn sum(mut values: impl Iterator<Item = u64>) -> Outcome<u64> {
    values.try_fold(0u64, |a, b| {
        a.checked_add(b).ok_or("geometry sum overflow".into())
    })
}
fn times(a: u64, b: u64) -> Outcome<u64> {
    a.checked_mul(b).ok_or("geometry product overflow".into())
}
fn fraction(a: u64, b: u64) -> Option<f64> {
    (b != 0).then(|| a as f64 / b as f64)
}
fn csv_text(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

pub fn summarize(geometry: &FrameGeometry) -> Outcome<(Value, String)> {
    let retention = geometry
        .totals
        .boolean_retention
        .as_ref()
        .ok_or("retention scan missing")?;
    require(
        retention.violated_boolean_cells == 0,
        "actual aggregate has false Boolean cells",
    )?;
    let rows = &geometry.components;
    let weighted = |predicate: &dyn Fn(&ComponentGeometry) -> bool| -> Outcome<Value> {
        let selected = rows
            .iter()
            .filter(|row| row.visits > 0 && predicate(row))
            .collect::<Vec<_>>();
        let packs = sum(selected.iter().map(|row| {
            row.boolean_retention
                .as_ref()
                .unwrap()
                .retained_row_pack_capacity
        }))?;
        let nonzero = sum(selected
            .iter()
            .map(|row| row.boolean_retention.as_ref().unwrap().nonzero_abc_packs))?;
        let live = sum(selected.iter().map(|row| {
            row.boolean_retention
                .as_ref()
                .unwrap()
                .retained_live_lane_capacity
        }))?;
        let padding = sum(selected.iter().map(|row| {
            row.boolean_retention
                .as_ref()
                .unwrap()
                .retained_padding_lanes
        }))?;
        Ok(
            json!({"components":selected.len(),"visits":sum(selected.iter().map(|row|row.visits))?,
            "retained_boolean_packs":packs,"nonzero_abc_packs":nonzero,
            "retained_live_lanes":live,"retained_padding_lanes":padding,
            "share_of_retained_boolean_packs":fraction(packs,retention.retained_row_pack_capacity),
            "share_of_nonzero_abc_packs":fraction(nonzero,retention.nonzero_abc_packs),
            "share_of_retained_padding_lanes":fraction(padding,retention.retained_padding_lanes)}),
        )
    };
    let mut thresholds = vec![];
    for limit in [1, 4, 16, 64] {
        thresholds
            .push(json!({"visits_at_most":limit,"weighted":weighted(&|row|row.visits<=limit)?}));
    }
    let summary = json!({"scope":"actual final prepared bridge (912 components); helpers, providers, entry and public transports included",
        "no_frame_copies":true,"scan_outside_proving_timers":true,
        "retained_boolean_packs":retention.retained_row_pack_capacity,
        "retained_pack_definition":"sum of retained whole Boolean rows times ceil(component visits/64); zero packs inside retained rows remain work",
        "nonzero_abc_packs":retention.nonzero_abc_packs,
        "retained_live_lanes":retention.retained_live_lane_capacity,
        "retained_padding_lanes":retention.retained_padding_lanes,
        "retained_lane_utilization":fraction(retention.retained_live_lane_capacity,
            retention.retained_live_lane_capacity.checked_add(retention.retained_padding_lanes).ok_or("lane sum overflow")?),
        "nonzero_abc_lanes":retention.nonzero_abc_lanes,
        "cold_tail_thresholds":thresholds,"strictly_fewer_than64_visits":weighted(&|row|row.visits<64)?,
        "source_bits_B":geometry.totals.source_bits,
        "matrix_entry_invocations_M":sum(geometry.totals.source_matrix_entry_invocations.iter().copied())?,
        "matrix_scope":"precanonical source matrix terms including constants and port projections; dedicated Keccak receipt support listed separately",
        "implicit_keccak_receipt_entry_invocations":geometry.totals.implicit_keccak_receipt_entry_invocations,
        "component_count_is_not_weighting":true});
    let mut header = vec![
        "id",
        "name",
        "visits",
        "words_per_visit",
        "words",
        "bits",
        "boolean_declared_rows",
        "boolean_support_rows",
        "retained_boolean_rows",
        "retained_boolean_packs",
        "nonzero_abc_packs",
        "zero_packs_inside_retained_rows",
        "retained_live_lanes",
        "retained_padding_lanes",
        "nonzero_abc_lanes",
        "false_boolean_cells",
        "native_declared_rows",
        "native_row_visits",
        "packet_slots_per_visit",
        "packet_slot_visits",
        "packet_words_per_visit",
        "packet_word_visits",
        "implicit_keccak_receipt_terms_per_visit",
        "implicit_keccak_receipt_term_visits",
        "keccak_permutations",
        "wide_integer_products",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for channel in geometry.matrix_channels {
        header.push(format!("{channel}_terms_per_visit"));
        header.push(format!("{channel}_term_visits"));
    }
    let mut csv = header.join(",") + "\n";
    for row in rows {
        let r = row
            .boolean_retention
            .as_ref()
            .ok_or("component retention scan missing")?;
        let slots = sum(row.packet_slots_per_visit.iter().copied())?;
        let mut fields = vec![
            row.id.to_string(),
            csv_text(&row.name),
            row.visits.to_string(),
            row.source_words_per_visit.to_string(),
            row.source_words.to_string(),
            row.source_bits.to_string(),
            row.boolean_declared_rows.to_string(),
            row.boolean_channel_support_rows
                .iter()
                .max()
                .unwrap()
                .to_string(),
            r.retained_rows.to_string(),
            r.retained_row_pack_capacity.to_string(),
            r.nonzero_abc_packs.to_string(),
            r.zero_packs_inside_retained_rows.to_string(),
            r.retained_live_lane_capacity.to_string(),
            r.retained_padding_lanes.to_string(),
            r.nonzero_abc_lanes.to_string(),
            r.violated_boolean_cells.to_string(),
            row.native_declared_rows.to_string(),
            times(row.native_declared_rows, row.visits)?.to_string(),
            slots.to_string(),
            times(slots, row.visits)?.to_string(),
            row.packet_words_per_visit.to_string(),
            times(row.packet_words_per_visit, row.visits)?.to_string(),
            row.implicit_keccak_receipt_entries_per_visit.to_string(),
            times(row.implicit_keccak_receipt_entries_per_visit, row.visits)?.to_string(),
            row.keccak_permutations.to_string(),
            row.wide_integer_products.to_string(),
        ];
        for entries in row.source_matrix_entries_per_visit {
            fields.push(entries.to_string());
            fields.push(times(entries, row.visits)?.to_string());
        }
        require(fields.len() == header.len(), "geometry CSV columns differ")?;
        csv.push_str(&fields.join(","));
        csv.push('\n');
    }
    Ok((summary, csv))
}

pub fn root_budget(paths: Value, whole: f64) -> Outcome<Value> {
    let roots = paths
        .as_array()
        .ok_or("trace paths missing")?
        .iter()
        .filter(|row| row["path"].as_array().is_some_and(|path| path.len() == 1))
        .cloned()
        .collect::<Vec<_>>();
    let exact = |name: &str| -> Outcome<f64> {
        let found = roots
            .iter()
            .filter(|row| row["path"][0].as_str() == Some(name))
            .collect::<Vec<_>>();
        require(
            found.len() == 1 && found[0]["calls"].as_u64() == Some(1),
            &format!("expected one singleton root: {name}"),
        )?;
        let value = found[0]["inclusive_ms"]
            .as_f64()
            .ok_or("root duration missing")?;
        require(value.is_finite() && value >= 0., "invalid root duration")?;
        Ok(value)
    };
    let commit = exact("Tiled commitment")?;
    let pcs = exact("Tiled PCS opening")?;
    let scatter = exact("Tiled scatter and linear maps")?;
    let iop = IOP_ROOTS
        .iter()
        .map(|name| exact(name))
        .collect::<Outcome<Vec<_>>>()?
        .iter()
        .sum::<f64>();
    let all = roots
        .iter()
        .map(|row| row["inclusive_ms"].as_f64().ok_or("root duration missing"))
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .sum::<f64>();
    let residual = whole - all;
    require(
        whole.is_finite() && all >= scatter + commit + pcs + iop - 1e-6 && residual >= -1e-6,
        "root spans overlap or exceed traced prover wall time",
    )?;
    Ok(
        json!({"whole_traced_prove_after_pack_ms":whole,"scatter_and_maps_ms":scatter,
        "commitment_ms":commit,"pcs_opening_ms":pcs,"selected_iop_root_names":IOP_ROOTS,
        "selected_iop_root_sum_ms":iop,"all_root_sum_ms":all,"all_nonoverlapping_roots":roots,
        "unspanned_producer_residual_ms":residual,"noncommit_nonpcs_root_sum_ms":all-commit-pcs,
        "inclusive_prove_minus_commitment_and_pcs_ms":whole-commit-pcs,
        "accounting_identity_error_ms":(whole-commit-pcs)-(all-commit-pcs+residual),
        "all_other_roots_and_ood_counted_once":true,"no_mixed_traced_untraced_subtraction":true,
        "scope":"root-only wall spans; nested stages are not added again; residual includes unspanned stack conversion/drop/OOD work"}),
    )
}
