//! Frozen e32 stock mixed backend for the shared 397-live/18-inactive catalogue.
//! Deliberately rejecting producer calibration; no backend or relation changes.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{
    description::{AffineBit, Relation},
    dsl::word::{self, Compiled, link::Boundary, single_tiling::{StockMixedProgram, StockMixedProof}},
    verifier::{Header, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, io::{BufRead, Write}, path::{Path, PathBuf}, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const COMPONENTS: usize = 415;
const INACTIVE: usize = 18;
const IOP_ROOTS: [&str; 5] = ["Mul256 reduction", "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer", "Tiled universal contraction", "Initial tiling"];
fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000. }
fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn write_json(path: impl AsRef<Path>, value: &Value) -> Outcome<()> {
    let file = std::fs::File::create(path)?;
    let mut file = std::io::BufWriter::new(file);
    serde_json::to_writer_pretty(&mut file, value)?;
    file.flush()?;
    Ok(())
}
fn reply(value: &Value) -> Outcome<()> {
    let stdout = std::io::stdout(); let mut out = stdout.lock();
    serde_json::to_writer(&mut out, value)?; out.write_all(b"\n")?; out.flush()?; Ok(())
}
fn checked_file(record: &Value, path_key: &str, parent: &Path) -> Outcome<(PathBuf, Vec<u8>, String)> {
    let raw = PathBuf::from(record[path_key].as_str().ok_or("missing artifact path")?);
    let path = if raw.is_absolute() { raw } else { parent.join(raw) };
    let bytes = std::fs::read(&path)?; let actual = sha(&bytes);
    if record["sha256"].as_str() != Some(actual.as_str()) {
        return Err(format!("artifact hash mismatch: {}", path.display()).into());
    }
    Ok((path, bytes, actual))
}
struct HashWriter { bytes: usize, state: Sha256 }
impl Write for HashWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes += bytes.len(); self.state.update(bytes); Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}
fn description(sources: &[Compiled], counts: &[u32]) -> Outcome<Value> {
    let mut descriptions = Vec::with_capacity(sources.len());
    for (id, (source, &count)) in sources.iter().zip(counts).enumerate() {
        let images = source.images()?;
        descriptions.push(json!({
        "id": id, "name": source.source().name, "count": count,
        "public_description": source.public_description(),
        "layout": source.layout().iter().map(|word| json!({
            "column": word.column, "name": word.name, "role": word.role,
            "auxiliary_kind": word.auxiliary_kind.map(|kind| format!("{kind:?}")),
        })).collect::<Vec<_>>(),
        "images": images,
        }));
    }
    Ok(json!(descriptions))
}
fn backend_metadata(program: &StockMixedProgram, sources: &[Compiled], counts: &[u32]) -> Value {
    let components = sources.iter().zip(program.lowered_locals()).zip(counts).enumerate()
        .map(|(id, ((source, local), &count))| {
            let c = &program.source().components[id];
            let mut originals = local.backend_to_original().iter().flatten().copied().collect::<Vec<_>>();
            originals.sort_unstable();
            assert_eq!(originals, (0..source.witness_words() as u32).collect::<Vec<_>>());
            let auxiliary_words = local.backend_to_original().iter().filter(|column| column.is_none()).count();
            assert_eq!(c.witness_words as usize, source.witness_words() + auxiliary_words);
            let boolean = c.local_r1cs();
            let spans = boolean.map_or([0; 3], |layer| [&layer.left, &layer.right, &layer.add]
                .map(|rows| rows.iter().rposition(|row| row.constant || !row.terms.is_empty()).map_or(0, |i| i + 1)));
            let bool_rows = boolean.map_or(0, |layer| layer.left.len());
            let bool_terms = boolean.map_or(0, |layer| [&layer.left, &layer.right, &layer.add]
                .into_iter().flatten().map(|row| row.terms.len() + usize::from(row.constant)).sum::<usize>());
            let native = match &c.relation { Relation::FieldR1cs { rows } | Relation::MixedR1cs { rows, .. } => rows.as_slice(), _ => &[] };
            json!({"id": id, "name": source.source().name, "count": count,
                "original_words_per_visit": source.witness_words(), "backend_words_per_visit": c.witness_words,
                "backend_added_auxiliary_words_per_visit": auxiliary_words,
                "each_original_word_occurs_exactly_once": true,
                "original_to_backend": local.original_to_backend(), "backend_to_original": local.backend_to_original(),
                "boolean_prefix_words": local.boolean_words(), "boolean_rows": bool_rows,
                "boolean_terms_including_affine_constants": bool_terms, "boolean_channel_support_spans": spans,
                "nominal_processed_boolean_row_packs": usize::try_from(count).unwrap() * spans.into_iter().max().unwrap(),
                "allocated_boolean_channel_bytes": 8 * usize::try_from(count).unwrap() * spans.iter().sum::<usize>(),
                "native_rows": native.len(), "direct_native_word_rows": local.native_word_rows.len(),
                "native_legacy_affine_terms": native.iter().flatten().map(|row| row.terms.len() + usize::from(row.constant != [0, 0])).sum::<usize>(),
                "send_slots": c.left.len(), "receive_slots": c.right.len(),
                "source_auxiliary_projections": local.auxiliary_projections.iter().map(|p| json!({
                    "original_column": p.original_column, "backend_column": p.backend_column, "kind": format!("{:?}", p.kind),
                })).collect::<Vec<_>>(),
                "backend_auxiliary_projections": local.backend_auxiliary_projections.iter().map(|p| json!({
                    "backend_column": p.backend_column, "kind": format!("{:?}", p.kind),
                })).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>();
    let sum = |field: &str| components.iter().map(|c| c[field].as_u64().unwrap() * c["count"].as_u64().unwrap()).sum::<u64>();
    json!({"components": components, "original_live_words": sum("original_words_per_visit"),
        "backend_live_words_excluding_entry": sum("backend_words_per_visit"),
        "backend_added_live_auxiliary_words": sum("backend_added_auxiliary_words_per_visit"),
        "backend_added_live_auxiliary_payload_bytes": 8 * sum("backend_added_auxiliary_words_per_visit"),
        "live_boolean_rows": sum("boolean_rows"), "live_boolean_terms": sum("boolean_terms_including_affine_constants"),
        "live_native_rows": sum("native_rows"), "entry_id": program.source().entry,
        "entry_words": 1, "entry_count": 1, "entry_frame": [0], "public_input": program.statement().public_input,
        "component_axis_bits": program.verifier().program().components.len().next_power_of_two().trailing_zeros(),
        "row_axis_bits": program.verifier().program().output_bits,
        "input_axis_bits": program.verifier().program().input_bits,
        "tuple_words": program.verifier().program().tuple_words,
        "boundary": Boundary::default(), "whole_opening_ring_switch_stock_intermediate": true,
        "no_secondary_tiling": true})
}
fn validate_frames(frames: &Frames, sources: &[Compiled], counts: &[u32]) -> Outcome<()> {
    if frames.len() != COMPONENTS { return Err("source frame directory must have 415 slots".into()); }
    for ((rows, source), &count) in frames.iter().zip(sources).zip(counts) {
        if rows.len() != count as usize || rows.iter().any(|row| row.len() != source.witness_words()) {
            return Err("source frame count or physical width mismatch".into());
        }
    }
    Ok(())
}
fn checked_projection(program: &StockMixedProgram, frames: &Frames) -> Outcome<Frames> {
    let projected = program.project_frames(frames)?;
    if projected.len() != COMPONENTS + 1 || projected[COMPONENTS] != vec![vec![0]] {
        return Err("actual appended legacy entry frame mismatch".into());
    }
    for ((original, backend), local) in frames.iter().zip(&projected).zip(program.lowered_locals()) {
        if original.len() != backend.len() { return Err("projected visit count mismatch".into()); }
        for (original, backend) in original.iter().zip(backend) {
            if local.restore_frame(backend)? != *original { return Err("backend projection did not restore original words exactly".into()); }
        }
    }
    Ok(projected)
}
fn bit(form: &AffineBit, frame: &[u64]) -> bool {
    form.terms.iter().fold(form.constant, |v, &i| v ^ (frame[i as usize / 64] >> (i % 64) & 1 != 0))
}
fn abc_inventory(program: &StockMixedProgram, projected: &Frames) -> Value {
    let components = program.source().components.iter().zip(projected).enumerate().map(|(id, (c, frames))| {
        let mut kept = 0usize; let mut violated = 0usize;
        if let Some(layer) = c.local_r1cs() {
            for frame in frames {
                for ((a, b), z) in layer.left.iter().zip(&layer.right).zip(&layer.add) {
                    let (a, b, z) = (bit(a, frame), bit(b, frame), bit(z, frame));
                    kept += usize::from(a || b || z); violated += usize::from((a && b) != z);
                }
            }
        }
        json!({"id": id, "visits": frames.len(), "kept_boolean_row_packs": kept, "violated_boolean_rows": violated})
    }).collect::<Vec<_>>();
    json!({"kept_boolean_row_packs": components.iter().map(|c| c["kept_boolean_row_packs"].as_u64().unwrap()).sum::<u64>(),
        "violated_boolean_rows": components.iter().map(|c| c["violated_boolean_rows"].as_u64().unwrap()).sum::<u64>(),
        "native_satisfaction_not_scanned": true, "components": components})
}
fn geometry(program: &StockMixedProgram, header: &Header, compact: usize, proof: &[u8]) -> Value {
    let stack = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane = 1usize << (stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written = compact.max(1).next_multiple_of(lane);
    assert_eq!(usize::from(*proof.last().unwrap()), written / lane);
    json!({"compact_words": compact, "header_word_bits": header.word_bits, "header_instance_bits": header.instance_bits,
        "component_axis_bits": program.verifier().program().components.len().next_power_of_two().trailing_zeros(),
        "row_axis_bits": program.verifier().program().output_bits, "input_axis_bits": program.verifier().program().input_bits,
        "pcs_stack_log": stack, "pcs_domain_words": 1usize << stack, "pcs_written_words": written,
        "words_per_lane": lane, "written_lanes": written / lane, "proof_lane_tag": proof.last().unwrap(),
        "log_inverse_rate": 1, "encoded_domain_log": stack + 1})
}
fn root_budget(profile: &trace_profile::Profile, whole: f64) -> Outcome<Value> {
    let paths = profile.tree_report();
    let roots = paths.as_array().ok_or("span tree missing")?.iter()
        .filter(|v| v["path"].as_array().is_some_and(|p| p.len() == 1)).cloned().collect::<Vec<_>>();
    let root = |name: &str| -> Outcome<f64> {
        let found = roots.iter().filter(|v| v["path"][0].as_str() == Some(name)).collect::<Vec<_>>();
        if found.len() != 1 || found[0]["calls"].as_u64() != Some(1) { return Err(format!("expected one exact singleton root {name}").into()); }
        Ok(found[0]["inclusive_ms"].as_f64().ok_or("root duration missing")?)
    };
    let iop = IOP_ROOTS.iter().map(|name| root(name)).collect::<Outcome<Vec<_>>>()?.into_iter().sum::<f64>();
    let commitment = root("Tiled commitment")?; let pcs = root("Tiled PCS opening")?;
    let all = roots.iter().map(|v| v["inclusive_ms"].as_f64().unwrap()).sum::<f64>();
    let residual = whole - all;
    if residual < -1e-6 { return Err("root spans overlap or exceed traced producer time".into()); }
    Ok(json!({"whole_traced_proof_ms": whole, "selected_iop_root_names": IOP_ROOTS,
        "selected_iop_root_sum_ms": iop, "all_root_sum_ms": all, "all_nonoverlapping_roots": roots,
        "commitment_root_ms": commitment, "pcs_root_ms": pcs, "unspanned_producer_residual_ms": residual,
        "noncommit_nonpcs_root_sum_ms": all - commitment - pcs,
        "inclusive_producer_minus_commitment_and_pcs_ms": whole - commitment - pcs,
        "accounting_identity_error_ms": (whole - commitment - pcs) - (all - commitment - pcs + residual),
        "initial_ood_in_all_root_sum": true, "no_mixed_traced_untraced_subtraction": true}))
}
struct Timed {
    proof: StockMixedProof, compact: usize, projection: f64, packing: f64, proving: f64,
    backend: f64, projection_cleanup: f64, complete: f64,
}
fn timed_producer(program: &StockMixedProgram, frames: &Frames) -> Outcome<Timed> {
    let whole = Instant::now(); let started = Instant::now();
    let projected = program.project_frames(frames)?; let projection = ms(started);
    let backend_started = Instant::now(); let started = Instant::now();
    let (header, words) = pack_frames(program.verifier().program(), &projected, vec![])?;
    let packing = ms(started); let compact = words.len(); let started = Instant::now();
    let bytes = program.verifier().prove_owned(program.statement(), &header, words)?;
    let proving = ms(started); let backend = ms(backend_started); let started = Instant::now();
    drop(projected); let projection_cleanup = ms(started); let complete = ms(whole);
    Ok(Timed { proof: StockMixedProof { header, bytes }, compact, projection, packing, proving, backend, projection_cleanup, complete })
}
fn main() -> Outcome<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 { return Err("REQUEST_JSON FRESH_OUTPUT".into()); }
    let request_path = PathBuf::from(&args[0]); let parent = request_path.parent().unwrap_or(Path::new("."));
    let request_bytes = std::fs::read(&request_path)?; let request: Value = serde_json::from_slice(&request_bytes)?;
    if request["schemaVersion"].as_u64() != Some(1) { return Err("request schemaVersion must be 1".into()); }
    let output = PathBuf::from(&args[1]); if output.exists() { return Err("fresh output required".into()); }
    std::fs::create_dir_all(&output)?;
    parallel::set_num_threads(4); parallel::init();
    assert_eq!(parallel::num_threads(), 4); assert_eq!(rayon::current_num_threads(), 4);
    let (source_path, source_bytes, source_sha) = checked_file(&request["prepared_source"], "path", parent)?;
    let counts: Vec<u32> = serde_json::from_value(request["counts"].clone())?;
    let inactive: Vec<usize> = serde_json::from_value(request["inactive_indices"].clone())?;
    let inactive_set: BTreeSet<_> = inactive.iter().copied().collect();
    if counts.len() != COMPONENTS || inactive.len() != INACTIVE || inactive_set.len() != INACTIVE
        || inactive_set.iter().any(|&i| i >= COMPONENTS)
        || counts.iter().enumerate().any(|(i, &n)| n != u32::from(!inactive_set.contains(&i))) {
        return Err("expected 397 count-one bodies plus 18 distinct count-zero interfaces in 415 slots".into());
    }
    let started = Instant::now();
    let sources = word::compile_library(std::str::from_utf8(&source_bytes)?, &BTreeMap::new())?;
    let source_compile_ms = ms(started);
    if sources.len() != COMPONENTS { return Err("prepared source must contain all 415 index slots".into()); }
    write_json(output.join("description.json"), &description(&sources, &counts)?)?;
    let started = Instant::now(); let program = StockMixedProgram::new(&sources, &counts, &Boundary::default(), 1)?;
    let stock_setup_ms = ms(started);
    assert_eq!(program.source().entry as usize, COMPONENTS);
    assert_eq!(program.source().components.len(), COMPONENTS + 1);
    assert_eq!(program.statement().counts[..COMPONENTS], counts);
    assert_eq!(program.statement().counts[COMPONENTS], 1);
    assert_eq!(program.statement().public_input, vec![0]);
    write_json(output.join("statement.json"), &serde_json::to_value(program.statement())?)?;
    let context = &request["context"];
    let component = usize::try_from(context["component"].as_u64().ok_or("context component")?)?;
    let column = usize::try_from(context["column"].as_u64().ok_or("context column")?)?;
    let base = context["base"].as_u64().ok_or("context base must be exact u64 JSON integer")?;
    if component >= COMPONENTS || counts[component] != 1 || column >= sources[component].witness_words() {
        return Err("context must select a live actual source word".into());
    }
    let context_local = &program.lowered_locals()[component];
    if context_local.component.local_r1cs().is_some_and(|layer| !layer.left.is_empty()) || !context_local.native_word_rows.is_empty() {
        return Err("context source must have no actual local Boolean or native constraints".into());
    }
    let patterns = request["patterns"].as_array().ok_or("patterns missing")?;
    if patterns.len() != 2 { return Err("exactly the zero and dense shared patterns are required".into()); }
    let mut bases = BTreeMap::<String, Frames>::new(); let mut pattern_setup = Vec::new();
    for pattern in patterns {
        let name = pattern["name"].as_str().ok_or("pattern name missing")?.to_owned();
        if !matches!(name.as_str(), "zero_ordinary" | "deterministic_dense_ordinary") || bases.contains_key(&name) {
            return Err("duplicate or unsupported shared pattern".into());
        }
        let (path, bytes, hash) = checked_file(pattern, "frames_path", parent)?;
        let frames: Frames = serde_json::from_slice(&bytes)?; validate_frames(&frames, &sources, &counts)?;
        let started = Instant::now(); let projected = checked_projection(&program, &frames)?;
        let projection_validation_ms = ms(started);
        pattern_setup.push(json!({"name": name, "frames_path": path, "sha256": hash,
            "canonical_source_frames_sha256": sha(&serde_json::to_vec(&frames)?),
            "projection_and_exact_restoration_ms_outside_proving": projection_validation_ms,
            "actual_boolean_abc": abc_inventory(&program, &projected)}));
        bases.insert(name, frames);
    }
    let mut writer = HashWriter { bytes: 0, state: Sha256::new() };
    serde_json::to_writer(&mut writer, program.source())?;
    let source_rcs_bytes = writer.bytes; let source_rcs_sha = format!("{:x}", writer.state.finalize());
    write_json(output.join("setup.json"), &json!({"engine": "stock", "request_sha256": sha(&request_bytes),
        "frozen_runtime_source": "e32ca14e25309771142a339d761e86fd2f50236a",
        "prepared_source_path": source_path, "prepared_source_sha256": source_sha,
        "source_compile_ms_outside_proving": source_compile_ms, "stock_lower_and_key_setup_ms_outside_proving": stock_setup_ms,
        "stock_source_rcs_description_bytes": source_rcs_bytes, "stock_source_rcs_sha256": source_rcs_sha,
        "counts": counts, "inactive_indices": inactive, "context": context, "patterns": pattern_setup,
        "backend": backend_metadata(&program, &sources, &counts),
        "native_workers": parallel::num_threads(), "rayon_workers": rayon::current_num_threads(), "allocator": "System",
        "scope": "397 original common sources once plus 18 shared inactive interface stubs; deliberately invalid trace, full producer then expected rejection",
        "no_backend_changes": true, "source_boundary_empty": true}))?;
    let mut reports = Vec::<Value>::new();
    let mut retained = BTreeMap::<String, Vec<u8>>::new();
    reply(&json!({"event": "ready", "engine": "stock", "components": COMPONENTS}))?;
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let command: Value = serde_json::from_str(&line?)?;
        match command["op"].as_str() {
            Some("exit") => { reply(&json!({"event": "exit"}))?; return Ok(()); }
            Some("sample") => (), _ => return Err("unknown worker command".into()),
        }
        let name = command["pattern"].as_str().ok_or("sample pattern missing")?;
        let salt = command["salt"].as_u64().ok_or("sample salt missing")?;
        let warmup = command["warmup"].as_bool().ok_or("sample warmup missing")?;
        let trace = command["trace"].as_bool().ok_or("sample trace missing")?;
        let mut frames = bases.get(name).ok_or("unknown pattern")?.clone();
        frames[component][0][column] = base ^ salt;
        let frames_hash = sha(&serde_json::to_vec(&frames)?);
        let result = if trace {
            if warmup || salt != 1 { return Err("trace must replay measured salt 1".into()); }
            let expected = retained.get(name).ok_or("salt 1 untraced proof must precede diagnostic")?;
            let profile = trace_profile::Profile::default();
            let timed = tracing::subscriber::with_default(profile.clone(), || timed_producer(&program, &frames))?;
            if timed.proof.bytes != *expected { return Err("traced proof differs from same-salt untraced proof".into()); }
            let started = Instant::now(); let accepted = program.verify(&timed.proof);
            let rejection_ms = ms(started); if accepted { return Err("invalid calibration unexpectedly verified".into()); }
            let started = Instant::now(); let projected = checked_projection(&program, &frames)?;
            let validation_ms = ms(started); drop(projected);
            let diagnostic = json!({"scope": "complete source-frame producer including genuine projection, packing, full proof and projected-frame cleanup",
                "proof_byte_identical": true, "expected_rejection": true,
                "complete_from_source_frames_ms": timed.complete, "projection_ms": timed.projection,
                "packing_ms": timed.packing, "proof_ms": timed.proving, "backend_producer_ms": timed.backend,
                "projection_cleanup_ms": timed.projection_cleanup,
                "projection_restoration_validation_ms_outside_timing": validation_ms,
                "root_budget": root_budget(&profile, timed.complete)?, "spans": profile.report(),
                "span_paths": profile.tree_report(), "span_fields": profile.field_report(),
                "geometry": geometry(&program, &timed.proof.header, timed.compact, &timed.proof.bytes)});
            write_json(output.join(format!("{name}.diagnostic.json")), &diagnostic)?;
            json!({"event": "sample", "engine": "stock", "pattern": name, "salt": salt,
                "warmup": false, "trace": true, "diagnostic": diagnostic, "accepted": false,
                "source_frames_sha256": frames_hash, "proof_sha256": sha(&timed.proof.bytes), "proof_bytes": timed.proof.bytes.len(),
                "rejection_ms": rejection_ms})
        } else {
            let timed = timed_producer(&program, &frames)?;
            let started = Instant::now(); let accepted = program.verify(&timed.proof); let rejection_ms = ms(started);
            if accepted { return Err("invalid calibration unexpectedly verified".into()); }
            // This second deterministic projection/restoration is outside every primary clock.
            // The timed helper already released its projected frames before returning.
            let started = Instant::now(); let projected = checked_projection(&program, &frames)?;
            let validation_ms = ms(started);
            if salt == 1 && !warmup {
                retained.insert(name.to_owned(), timed.proof.bytes.clone());
                std::fs::write(output.join(format!("{name}.proof")), &timed.proof.bytes)?;
                write_json(output.join(format!("{name}.header.json")), &serde_json::to_value(&timed.proof.header)?)?;
                write_json(output.join(format!("{name}.source-frames.json")), &serde_json::to_value(&frames)?)?;
                write_json(output.join(format!("{name}.projected-frames.json")), &serde_json::to_value(&projected)?)?;
            }
            json!({"event": "sample", "engine": "stock", "pattern": name, "salt": salt, "warmup": warmup, "trace": false,
                "complete_from_source_frames_ms": timed.complete, "projection_ms": timed.projection,
                "packing_ms": timed.packing, "proof_ms": timed.proving, "backend_producer_ms": timed.backend,
                "projection_cleanup_ms": timed.projection_cleanup,
                "projection_restoration_validation_ms_outside_timing": validation_ms,
                "rejection_ms": rejection_ms, "rejection_is_not_valid_proof_verifier_cost": true,
                "accepted": false, "expected_rejection": true, "proof_bytes": timed.proof.bytes.len(),
                "source_frames_sha256": frames_hash, "proof_sha256": sha(&timed.proof.bytes),
                "geometry": geometry(&program, &timed.proof.header, timed.compact, &timed.proof.bytes)})
        };
        reports.push(result.clone()); write_json(output.join("reports.json"), &json!(reports))?; reply(&result)?;
    }
    // EOF is a clean attached-worker shutdown too; no background work survives.
    Ok(())
}
