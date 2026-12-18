//! Controlled ordinary Boolean input-bit/gate cross. Source-only checkpoint.
//! Explicit RCS rows preserve repeated gates that DSL lowering deduplicates.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;

use rcs::{
    Component, Program, Statement, Verifier,
    description::{AffineBit, FieldAffine, Layer, Relation, WordSource},
    verifier::{BooleanBackend, Header, Profile, SparseProgram, pack_frames},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write, path::PathBuf, time::Instant};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const NONCE: u64 = 0x91bb2b6c5d4a3987;
const IOP_ROOTS: [&str; 5] = [
    "Mul256 reduction", "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer", "Tiled universal contraction", "Initial tiling",
];

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000. }
fn number(value: &Value, key: &str) -> Outcome<usize> {
    Ok(usize::try_from(value[key].as_u64().ok_or("missing integer config field")?)?)
}
fn triple(value: &Value, key: &str) -> Outcome<[usize; 3]> {
    let a = value[key].as_array().ok_or("config cross must be an array")?;
    if a.len() != 3 { return Err("config cross must contain three values".into()); }
    let v = a.iter().map(|x| Ok(usize::try_from(x.as_u64().ok_or("cross integer")?)?))
        .collect::<Outcome<Vec<_>>>()?;
    Ok(v.try_into().unwrap())
}

struct CountBytes(usize);
impl Write for CountBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len(); Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}
fn description_bytes(value: &impl serde::Serialize) -> Outcome<usize> {
    let mut out = CountBytes(0);
    serde_json::to_writer(&mut out, value)?;
    Ok(out.0)
}

fn source(components: usize, q: usize, rows: usize) -> Outcome<Program> {
    if components == 0 || q == 0 || rows == 0 || q % 64 != 0 || rows % q != 0 {
        return Err("positive C, q and R; q must be a multiple of 64 dividing R".into());
    }
    let entry = u32::try_from(components)?;
    let bits = q.checked_mul(3).ok_or("source bit count overflow")?;
    let words = u32::try_from(bits / 64)?;
    u32::try_from(bits)?;
    u32::try_from(rows)?;
    let layer = Layer {
        left: (0..rows).map(|j| AffineBit::wire((j % q) as u32)).collect(),
        right: (0..rows).map(|j| AffineBit::wire((q + j % q) as u32)).collect(),
        add: (0..rows).map(|j| AffineBit::wire((2 * q + j % q) as u32)).collect(),
    };
    let ordinary = Component {
        subcircuits: vec![], witness_words: words,
        relation: Relation::R1cs { constraints: layer }, left: vec![], right: vec![],
    };
    let mut bodies = vec![ordinary; components];
    // Same one-word native public-entry convention as the established pilot.
    // The zero native row is fixed entry overhead, not part of Boolean G.
    bodies.push(Component {
        subcircuits: vec![], witness_words: 1,
        relation: Relation::FieldR1cs {
            rows: vec![std::array::from_fn(|_| FieldAffine::default())],
        },
        left: vec![],
        right: vec![vec![
            WordSource::Constant(0), WordSource::Constant(u64::from(entry)),
            WordSource::Witness(0),
        ]],
    });
    let program = Program { version: rcs::PROTOCOL_VERSION, entry, components: bodies };
    program.validate()?;
    Ok(program)
}

fn dense_word(component: usize, word: usize, rail: u64) -> u64 {
    let mut x = (component as u64).wrapping_mul(0x9e3779b97f4a7c15)
        ^ (word as u64).wrapping_mul(0xd6e8feb86659fd93)
        ^ rail;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn witness(components: usize, q: usize, nonce: u64) -> Frames {
    let words = q / 64;
    let mut frames = (0..components).map(|component| {
        let mut frame = vec![0; 3 * words];
        for word in 0..words {
            let a = dense_word(component, word, 0xb5297a4d83f26c91);
            let b = dense_word(component, word, 0x91bb2b6c5d4a3987) | !a;
            let c = a & b;
            assert_eq!(a | b, u64::MAX);
            frame[word] = a;
            frame[words + word] = b;
            frame[2 * words + word] = c;
        }
        vec![frame]
    }).collect::<Frames>();
    frames.push(vec![vec![nonce]]);
    frames
}
fn statement(components: usize, nonce: u64) -> Statement {
    Statement {
        counts: vec![1; components + 1], public_input: vec![nonce],
        initial_ram: vec![], final_ram: vec![], read_once: vec![], log_inv_rate: 1,
    }
}

fn geometry(key: &Verifier, header: &Header, compact: usize, proof: &[u8]) -> Value {
    let stack = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written = compact.max(1).next_multiple_of(lane_words);
    assert_eq!(usize::from(*proof.last().unwrap()), written / lane_words);
    json!({
        "compact_words": compact, "header": header,
        "component_axis_bits": key.program().components.len().next_power_of_two().trailing_zeros(),
        "row_axis_bits": key.program().output_bits, "input_axis_bits": key.program().input_bits,
        "pcs_stack_log": stack, "pcs_domain_words": 1usize << stack,
        "words_per_lane": lane_words, "written_lanes": written / lane_words,
        "written_words": written, "proof_lane_tag": proof.last().unwrap(),
        "log_inverse_rate": 1, "encoded_domain_log": stack + 1,
    })
}

fn accounting(profile: &trace_profile::Profile, whole_ms: f64) -> Outcome<Value> {
    let tree = profile.tree_report();
    let mut roots = BTreeMap::<String, (u64, f64)>::new();
    for node in tree.as_array().ok_or("span paths missing")? {
        let path = node["path"].as_array().ok_or("span path malformed")?;
        if path.len() != 1 { continue; }
        let name = path[0].as_str().ok_or("root name malformed")?.to_owned();
        let calls = node["calls"].as_u64().ok_or("root call count missing")?;
        let time = node["inclusive_ms"].as_f64().ok_or("root time missing")?;
        if roots.insert(name, (calls, time)).is_some() {
            return Err("duplicate singleton root path".into());
        }
    }
    let exactly_one = |name: &str| -> Outcome<f64> {
        let &(calls, time) = roots.get(name).ok_or("mandatory root missing")?;
        if calls != 1 { return Err("mandatory root must occur exactly once".into()); }
        Ok(time)
    };
    let iop_ms = IOP_ROOTS.iter().map(|s| exactly_one(s)).collect::<Outcome<Vec<_>>>()?
        .into_iter().sum::<f64>();
    let commitment_ms = exactly_one("Tiled commitment")?;
    let pcs_ms = exactly_one("Tiled PCS opening")?;
    let all_roots_ms = roots.values().map(|(_, t)| t).sum::<f64>();
    let residual_ms = whole_ms - all_roots_ms;
    if residual_ms < -1e-6 { return Err("root spans overlap/exceed whole wall time".into()); }
    let inclusive_ms = whole_ms - commitment_ms - pcs_ms;
    let other_roots_ms = all_roots_ms - commitment_ms - pcs_ms;
    assert!((inclusive_ms - other_roots_ms - residual_ms).abs() < 1e-6);
    Ok(json!({
        "root_spans_exact_singleton_paths": roots, "all_root_sum_ms": all_roots_ms,
        "selected_five_iop_root_names": IOP_ROOTS, "selected_five_iop_root_sum_ms": iop_ms,
        "unspanned_producer_residual_ms": residual_ms,
        "noncommit_nonpcs_root_sum_ms": other_roots_ms,
        "inclusive_producer_minus_commitment_and_pcs_ms": inclusive_ms,
        "identity": "inclusive_noncommit_nonpcs = noncommit_nonpcs_root_sum + unspanned_residual",
        "traced_only_no_subtraction_from_primary_medians": true,
    }))
}

fn cell(
    directory: &PathBuf, ordinal: usize, components: usize, q: usize, rows: usize,
    repetitions: usize,
) -> Outcome<()> {
    let output = directory.join(format!("cell-{ordinal}"));
    std::fs::create_dir(&output)?;
    let b = components.checked_mul(3).and_then(|x| x.checked_mul(q)).ok_or("B overflow")?;
    let g = components.checked_mul(rows).ok_or("G overflow")?;
    let m = g.checked_mul(3).ok_or("M overflow")?;
    let started = Instant::now();
    let program = source(components, q, rows)?;
    let source_ms = ms(started);
    let started = Instant::now();
    let source_bytes = description_bytes(&program)?;
    let source_serialization_ms = ms(started);
    let started = Instant::now();
    let mut frames = witness(components, q, NONCE);
    let witness_ms = ms(started);
    let started = Instant::now();
    rcs::programs::evm::validate::local_frames(&program, &frames)?;
    let local_validation_ms = ms(started);
    let started = Instant::now();
    let sparse = SparseProgram::from_rcs(
        &program, Profile { boolean: BooleanBackend::Rs64, ..Default::default() },
    )?;
    let sparse_lower_ms = ms(started);
    let mut counts = vec![[0usize; 3]; components];
    let mut boolean_entries = 0usize;
    for entry in &sparse.tensor {
        if entry.component as usize == components { continue; }
        let port = match entry.channel {
            rcs::verifier::Channel::BitA => 0,
            rcs::verifier::Channel::BitB => 1,
            rcs::verifier::Channel::BitC => 2,
            _ => return Err("unexpected ordinary component channel".into()),
        };
        assert!((entry.row as usize) < rows);
        assert!(entry.column.is_some() && entry.coefficient == [1, 0]);
        counts[entry.component as usize][port] += 1;
        boolean_entries += 1;
    }
    assert_eq!(boolean_entries, m);
    assert!(counts.iter().all(|v| *v == [rows; 3]));
    let sparse_entries = sparse.tensor.len();
    let started = Instant::now();
    let key = Verifier::from_sparse(sparse)?;
    let key_ms = ms(started);
    let started = Instant::now();
    let key_bytes = description_bytes(key.program())?;
    let key_serialization_ms = ms(started);
    assert_eq!(key.program().entry as usize, components);
    assert_eq!(key.program().components.len(), components + 1);
    // Release the redundant source descriptions before primary proof timing.
    drop(program);
    std::fs::write(output.join("setup.json"), serde_json::to_vec_pretty(&json!({
        "components_C": components, "visits_per_body_N": 1, "input_bits_per_rail_q": q,
        "boolean_rows_per_body_R": rows, "ordinary_function_bits_B": b,
        "formal_boolean_gate_rows_G": g, "unit_boolean_affine_occurrences_M": m,
        "distinct_AND_relations": components * q, "repetitions_per_distinct_relation": rows / q,
        "gate_repetition_is_algebraically_redundant_but_row_coordinates_are_retained": true,
        "entry_words": 1, "entry_bits_not_in_B": 64, "entry_native_zero_rows_not_in_G": 1,
        "all_bits_referenced": true, "disjoint_a_b_c_rails": true,
        "ordinary_packet_ports": 0, "public_entry_receipt": [0, components as u64, NONCE],
        "source_build_ms": source_ms, "source_description_bytes": source_bytes,
        "source_serialization_ms": source_serialization_ms, "witness_generation_ms": witness_ms,
        "local_validation_ms_outside_proving": local_validation_ms,
        "sparse_lower_ms": sparse_lower_ms, "sparse_tensor_entries": sparse_entries,
        "key_build_ms": key_ms, "key_description_bytes": key_bytes,
        "key_serialization_ms": key_serialization_ms,
        "nominal_row_packs": g, "kept_row_packs": g, "live_boolean_cells": g,
        "allocated_abc_payload_bytes": 24 * g, "primary_words_expected": b / 64 + 1,
        "witness_pattern": "deterministic dense a; b = independently seeded word OR NOT a; c = a AND b",
        "all_row_packs_retained_by": "a OR b = 0xffffffffffffffff in every operand word",
        "witness_seed_key": "component ID, word within rail, fixed distinct rail seed; no timing-dependent randomness",
        "primary_sample_order": "one warmup then fresh public nonce per salt",
    }))?)?;
    let mut samples = Vec::new();
    let mut retained: Option<(Header, Vec<u8>)> = None;
    for salt in 0..=repetitions {
        let nonce = NONCE ^ salt as u64;
        frames[components][0][0] = nonce;
        let public = statement(components, nonce);
        let total = Instant::now();
        let started = Instant::now();
        let (header, words) = pack_frames(key.program(), &frames, vec![])?;
        let packing_ms = ms(started);
        let compact = words.len();
        assert_eq!(compact, b / 64 + 1);
        let started = Instant::now();
        let proof = key.prove_owned(&public, &header, words)?;
        let proof_after_pack_ms = ms(started);
        let complete_prove_ms = ms(total);
        let started = Instant::now();
        assert!(key.verify(&public, &header, &proof));
        let verify_ms = ms(started);
        let actual_geometry = geometry(&key, &header, compact, &proof);
        if salt == 1 {
            std::fs::write(output.join("valid.proof"), &proof)?;
            std::fs::write(output.join("frames.json"), serde_json::to_vec(&frames)?)?;
            std::fs::write(output.join("header.json"), serde_json::to_vec(&header)?)?;
            std::fs::write(output.join("statement.json"), serde_json::to_vec(&public)?)?;
            retained = Some((header.clone(), proof.clone()));
        }
        samples.push(json!({
            "salt": salt, "warmup": salt == 0, "unsubscribed": true,
            "packing_ms": packing_ms, "proof_after_pack_ms": proof_after_pack_ms,
            "complete_prove_ms": complete_prove_ms, "verify_ms": verify_ms,
            "proof_bytes": proof.len(), "accepted": true, "geometry": actual_geometry,
        }));
        eprintln!("{}", json!({"cell": ordinal, "q": q, "R": rows, "salt": salt,
            "complete_prove_ms": complete_prove_ms, "accepted": true}));
    }
    frames[components][0][0] = NONCE ^ 1;
    let public = statement(components, NONCE ^ 1);
    let (header, words) = pack_frames(key.program(), &frames, vec![])?;
    let profile = trace_profile::Profile::default();
    let started = Instant::now();
    let proof = tracing::subscriber::with_default(profile.clone(), ||
        key.prove_owned(&public, &header, words))?;
    let traced_ms = ms(started);
    let (retained_header, retained_proof) = retained.unwrap();
    assert_eq!(proof, retained_proof);
    assert!(key.verify(&public, &header, &proof));
    let diagnostic_accounting = accounting(&profile, traced_ms)?;
    let diagnostic = json!({
        "salt": 1, "traced_not_in_primary_medians": true, "proof_after_pack_ms": traced_ms,
        "proof_byte_identical": true, "accepted": true, "accounting": diagnostic_accounting,
        "spans": profile.report(), "span_paths": profile.tree_report(),
        "span_fields": profile.field_report(),
    });
    let mut controls = Vec::new();
    for reason in ["wrong_result", "wrong_entry_nonce"] {
        let mut bad = frames.clone();
        if reason == "wrong_result" { bad[0][0][2 * (q / 64)] ^= 1; }
        else { bad[components][0][0] ^= 1; }
        let (bad_header, words) = pack_frames(key.program(), &bad, vec![])?;
        let false_proof = key.prove_owned(&public, &bad_header, words)?;
        assert!(!key.verify(&public, &bad_header, &false_proof));
        std::fs::write(output.join(format!("{reason}.proof")), &false_proof)?;
        controls.push(json!({"reason": reason, "emitted_full_proof": true, "rejected": true}));
    }
    let mut wrong = public.clone();
    wrong.public_input[0] ^= 1;
    assert!(!key.verify(&wrong, &retained_header, &retained_proof));
    let mut trailing = retained_proof;
    trailing.push(0);
    assert!(!key.verify(&public, &retained_header, &trailing));
    std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&json!({
        "samples": samples, "diagnostic": diagnostic, "actual_false_proofs": controls,
        "wrong_public_statement_rejected": true, "trailing_byte_rejected": true,
        "scope": "valid controlled Boolean function-bit/formal-gate cross; not EVM",
    }))?)?;
    Ok(())
}

fn main() -> Outcome<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 3 { return Err("CONFIG_JSON FRESH_OUTPUT all|CELL_INDEX".into()); }
    let config: Value = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let components = number(&config, "components")?;
    let q = triple(&config, "q_bits")?;
    let r = triple(&config, "rows")?;
    let repetitions = number(&config, "measured_repetitions")?;
    if !(q[0] < q[1] && q[1] < q[2] && r[0] < r[1] && r[1] < r[2])
        || repetitions == 0 || repetitions > 32 {
        return Err("ordered distinct cross coordinates and 1..32 measurements required".into());
    }
    let cross = [(q[0], r[1]), (q[1], r[1]), (q[2], r[1]), (q[1], r[0]), (q[1], r[2])];
    for &(q, rows) in &cross {
        if components == 0 || q == 0 || rows == 0 || q % 64 != 0 || rows % q != 0 {
            return Err("every cross cell requires positive C, q and R; 64 divides q and q divides R".into());
        }
    }
    let chosen = if args[2] == "all" { None } else { Some(args[2].parse::<usize>()?) };
    if chosen.is_some_and(|i| i >= cross.len()) { return Err("cell index outside five-cell cross".into()); }
    let directory = PathBuf::from(&args[1]);
    if directory.exists() { return Err("fresh output required".into()); }
    std::fs::create_dir_all(&directory)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    std::fs::write(directory.join("config.json"), serde_json::to_vec_pretty(&config)?)?;
    for (ordinal, &(q, rows)) in cross.iter().enumerate() {
        if chosen.is_none_or(|i| i == ordinal) {
            cell(&directory, ordinal, components, q, rows, repetitions)?;
        }
    }
    println!("{}", json!({"completed": true, "cells": chosen.map_or(5, |_| 1),
        "native_workers": 4, "rayon_workers": 4, "no_backend_rebuild": true}));
    Ok(())
}
