//! Actual closed historical message: untraced complete latency and a separate
//! diagnostic span budget. No Osaka, transaction or block validity is claimed.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;

use rcs::{
    Verifier,
    programs::evm::{
        circuit, ecrecover, message_proof,
        message_witness::MessageWitness,
        restricted_shanghai,
        visit_geometry::{PreparedGeometry, Scan},
    },
    verifier::{BooleanBackend, Profile, pack_frames},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Instant};

const ORIGINAL_SHA: &str = "7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd";
const GUARDED_SHA: &str = "4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e";
const WORKER_SHA: &str = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff";
const ORIGINAL_WITNESS: &str = "9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987";
const GUARDED_WITNESS: &str = "9d3c50504ac1f460e941f905f718f28fe48f90d982c3edb841adf21e7d27e22f";
const ORIGINAL_PROOF: &str = "72988d10f3dfff9beb5df33cf984e4d6b5092a24dc7d5914608a6e60a9fcf95f";
const GUARDED_PROOF: &str = "0516f53cf0c3c0db1409a758317ed96cbaf1dfe611ebae73cee9914f866a3c00";
const IOP_ROOTS: [&str; 5] = [
    "Mul256 reduction",
    "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer",
    "Tiled universal contraction",
    "Initial tiling",
];
const PREP_ROOT: &str = "Tiled scatter and linear maps";
const COMMIT_ROOT: &str = "Tiled commitment";
const PCS_ROOT: &str = "Tiled PCS opening";
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn require(condition: bool, message: &str) -> Outcome<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read(path: &PathBuf, expected: &str) -> Outcome<Vec<u8>> {
    let bytes = fs::read(path)?;
    require(
        digest(&bytes) == expected,
        &format!("pinned input hash mismatch: {}", path.display()),
    )?;
    Ok(bytes)
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}
fn root_budget(trace: &trace_profile::Profile, whole: f64) -> Outcome<Value> {
    let paths = trace.tree_report();
    let roots = paths
        .as_array()
        .ok_or("trace paths missing")?
        .iter()
        .filter(|v| v["path"].as_array().is_some_and(|p| p.len() == 1))
        .cloned()
        .collect::<Vec<_>>();
    let exact = |name: &str| -> Outcome<f64> {
        let found = roots
            .iter()
            .filter(|v| v["path"][0].as_str() == Some(name))
            .collect::<Vec<_>>();
        require(
            found.len() == 1 && found[0]["calls"].as_u64() == Some(1),
            &format!("expected one exact singleton root: {name}"),
        )?;
        let duration = found[0]["inclusive_ms"]
            .as_f64()
            .ok_or("root duration missing")?;
        require(
            duration.is_finite() && duration >= 0.,
            "invalid root duration",
        )?;
        Ok(duration)
    };
    let iop = IOP_ROOTS
        .iter()
        .map(|name| exact(name))
        .collect::<Outcome<Vec<_>>>()?;
    let scatter = exact(PREP_ROOT)?;
    let commitment = exact(COMMIT_ROOT)?;
    let pcs = exact(PCS_ROOT)?;
    let all = roots
        .iter()
        .map(|v| v["inclusive_ms"].as_f64().ok_or("root duration missing"))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .sum::<f64>();
    let iop_sum = iop.iter().sum::<f64>();
    let selected = scatter + commitment + pcs + iop_sum;
    let other = all - selected;
    let remainder = whole - all;
    require(
        other >= -1e-6 && remainder >= -1e-6,
        "root spans overlap or exceed traced prover wall time",
    )?;
    let ring = paths
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["path"] == json!([PCS_ROOT, "Ring switch"]))
        .map(|v| v["inclusive_ms"].clone());
    Ok(json!({"whole_traced_prove_after_pack_ms":whole,
        "disjoint_wall_budget_ms":{"scatter_and_maps":scatter,"commitment":commitment,
            "mul256_reduction":iop[0],"keccak_tail_rounds11_through1":iop[1],
            "common_quadratic_bus_and_keccak_base":iop[2],"universal_contraction":iop[3],
            "initial_tiling":iop[4],"pcs_opening_including_ring_switch":pcs,
            "other_instrumented_roots":other,"unspanned_remainder":remainder},
        "iop_reduction_five_root_names":IOP_ROOTS,"iop_reduction_five_root_sum_ms":iop_sum,
        "inclusive_prove_minus_commitment_and_pcs_ms":whole-commitment-pcs,
        "all_root_sum_ms":all,"unattributed_vs_eight_named_roots_ms":whole-selected,
        "nested_ring_switch_inside_pcs_ms_not_added_again":ring,
        "all_nonoverlapping_roots":roots,"span_paths":paths,"span_fields":trace.field_report(),
        "accounting":"five IOP roots exclude scatter,commitment,PCS; common root includes joint bus and Keccak base; root-only wall spans, not worker CPU sums; raw remainder is not clamped"}))
}

fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    require(
        parallel::num_threads() == 4 && rayon::current_num_threads() == 4,
        "worker count differs",
    )?;
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(
        args.len() == 6,
        "original|guarded SOURCE WORKER_OR_DASH CLOSED_WITNESS ACCEPTED_PROOF FRESH_OUTPUT",
    )?;
    let guarded = match args[0].as_str() {
        "original" => false,
        "guarded" => true,
        _ => return Err("invalid source mode".into()),
    };
    let output = PathBuf::from(&args[5]);
    require(!output.exists(), "fresh profile output required")?;
    let load = Instant::now();
    let source = read(
        &PathBuf::from(&args[1]),
        if guarded { GUARDED_SHA } else { ORIGINAL_SHA },
    )?;
    let witness_bytes = read(
        &PathBuf::from(&args[3]),
        if guarded {
            GUARDED_WITNESS
        } else {
            ORIGINAL_WITNESS
        },
    )?;
    let reference_proof = read(
        &PathBuf::from(&args[4]),
        if guarded {
            GUARDED_PROOF
        } else {
            ORIGINAL_PROOF
        },
    )?;
    let witness: MessageWitness = serde_json::from_slice(&witness_bytes)?;
    require(
        witness.claim.native_receipts.is_empty(),
        "this fixed tx0 witness must have no native receipts",
    )?;
    let load_and_parse_ms = ms(load);
    let compile = Instant::now();
    let (program, names) = if guarded {
        let worker = read(&PathBuf::from(&args[2]), WORKER_SHA)?;
        let compiled = circuit::compile_with_appended_workers(
            std::str::from_utf8(&source)?,
            0,
            std::str::from_utf8(&worker)?,
        )?;
        require(
            compiled.1.len() == 898
                && witness.frames.len() == 898
                && compiled.1[897] == ecrecover::SUCCESS_COMPONENT
                && witness.frames[897].is_empty(),
            "guarded worker inventory/count differs",
        )?;
        restricted_shanghai::audit_rust_tail(&compiled.0.source, &compiled.1)?;
        compiled
    } else {
        require(
            args[2] == "-",
            "original mode requires dash, no appended worker",
        )?;
        let compiled = circuit::compile(std::str::from_utf8(&source)?, 0)?;
        require(compiled.1.len() == 897, "original inventory differs")?;
        compiled
    };
    let source_compile_ms = ms(compile);
    drop(source);
    let collect = Instant::now();
    let geometry = PreparedGeometry::new(&program.source, &names)?
        .collect(&witness.frames, Scan::BooleanRetention)?;
    require(
        geometry
            .totals
            .boolean_retention
            .as_ref()
            .ok_or("Boolean retention missing")?
            .violated_boolean_cells
            == 0,
        "actual witness has false Boolean cells",
    )?;
    let geometry_ms = ms(collect);
    let prepare = Instant::now();
    let prepared = message_proof::prepare_many(program, &names, vec![witness])?;
    let validation_and_public_preparation_ms = ms(prepare);
    require(
        prepared.validation.pending_native_checks == 0
            && prepared.statement.counts[prepared.bridge.original_components()] == 1,
        "typed prepared message has wrong native/entry counts",
    )?;
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Profile::default()
    };
    let build = Instant::now();
    let key = Verifier::from_rcs(prepared.bridge.source(), profile)?;
    let key_ms = ms(build);
    let mut samples = vec![];
    let mut retained = None;
    let mut header_json = None;
    for repetition in 0..4 {
        let whole = Instant::now();
        let pack = Instant::now();
        let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
        let packed_words = words.len();
        let pack_ms = ms(pack);
        let prove = Instant::now();
        let proof = key.prove_owned(&prepared.statement, &header, words)?;
        let prove_after_pack_ms = ms(prove);
        let complete_producer_ms = ms(whole);
        let verify = Instant::now();
        let accepted = key.verify(&prepared.statement, &header, &proof);
        let verify_ms = ms(verify);
        require(
            accepted && proof == reference_proof,
            "untraced actual proof rejected or differs from accepted frozen stream",
        )?;
        if repetition == 1 {
            retained = Some(proof.clone());
            header_json = Some(serde_json::to_value(&header)?);
        }
        samples.push(json!({"repetition":repetition,"warmup":repetition==0,"traced":false,
            "pack_ms":pack_ms,"prove_after_pack_ms":prove_after_pack_ms,"complete_producer_ms":complete_producer_ms,
            "verify_ms":verify_ms,"packed_words":packed_words,"proof_bytes":proof.len(),
            "proof_sha256":digest(&proof),"accepted":true,"accepted_reference_stream_exact":true}));
        eprintln!(
            "{}",
            json!({"repetition":repetition,"warmup":repetition==0,"prove_after_pack_ms":prove_after_pack_ms,"accepted":true})
        );
    }
    // This sole traced call is a diagnostic, never a primary latency sample.
    let pack = Instant::now();
    let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let traced_pack_ms = ms(pack);
    let trace = trace_profile::Profile::default();
    let traced = Instant::now();
    let proof = tracing::subscriber::with_default(trace.clone(), || {
        key.prove_owned(&prepared.statement, &header, words)
    })?;
    let traced_prove_after_pack_ms = ms(traced);
    require(
        proof == reference_proof && proof == *retained.as_ref().unwrap(),
        "traced proof stream differs",
    )?;
    let verify = Instant::now();
    require(
        key.verify(&prepared.statement, &header, &proof),
        "traced proof rejects",
    )?;
    let traced_verify_ms = ms(verify);
    let budget = root_budget(&trace, traced_prove_after_pack_ms)?;
    let mut changed = prepared.statement.clone();
    let summary = changed
        .read_once
        .iter_mut()
        .find(|row| row.len() > 4 && row[0] == 1 && row[1] == 95)
        .ok_or("public summary row absent")?;
    summary[4] ^= 1;
    require(
        !key.verify(&changed, &header, &proof),
        "changed public gas was accepted",
    )?;
    let mut changed_proof = proof.clone();
    changed_proof[0] ^= 1;
    require(
        !key.verify(&prepared.statement, &header, &changed_proof),
        "changed proof commitment was accepted",
    )?;
    let med = |field: &str| {
        median(
            samples
                .iter()
                .skip(1)
                .map(|s| s[field].as_f64().unwrap())
                .collect(),
        )
    };
    let report = json!({"scope":"actual historical tx0 admitted-message IOP stage profile; original897/guarded-Shanghai898 are not Osaka block validation",
        "mode":args[0],"profile":profile,"input_witness_sha256":digest(&witness_bytes),
        "reference_proof_sha256":digest(&reference_proof),"program_id":format!("{:?}",key.program_id()),
        "source_components":prepared.bridge.original_components(),"bridge_components":prepared.bridge.source().components.len(),
        "source_counts":prepared.validation.component_counts,"source_visits":prepared.validation.messages[0].total_visits,
        "source_witness_words":prepared.validation.messages[0].witness_words,
        "keccak_permutations":prepared.validation.messages[0].keccak_permutations,
        "wide_integer_products":prepared.validation.messages[0].wide_integer_products,
        "workers":{"native":4,"rayon":4},"setup_ms":{"saved_witness_load_and_parse":load_and_parse_ms,
            "source_compile":source_compile_ms,"geometry":geometry_ms,"validation_and_public_preparation":validation_and_public_preparation_ms,"key":key_ms},
        "witness_generation_measured":false,"untraced_samples":samples,
        "primary_medians_ms":{"pack":med("pack_ms"),"prove_after_pack":med("prove_after_pack_ms"),
            "complete_producer":med("complete_producer_ms"),"verify":med("verify_ms")},
        "diagnostic":{"traced_excluded_from_primary":true,"pack_ms":traced_pack_ms,"verify_ms":traced_verify_ms,
            "proof_stream_exact":true,"budget":budget},
        "correctness":{"all_five_complete_proofs_accepted":true,"all_reference_streams_exact":true,
            "changed_public_gas_rejected":true,"changed_proof_commitment_rejected":true},
        "sampling_scope":"one attached process/key; one warmup+three measured untraced identical-witness proofs, then one traced proof; no salt/witness mutation; not warm throughput or an extrapolated stage median",
        "artifact_io":"proof/report artifacts written after all samples; progress logs outside producer/verify timers; setup/packing/verification separate from prove_after_pack",
        "full_transaction_validity":false,"full_block_validity":false,"osaka_validity":false});
    fs::create_dir(&output)?;
    for (name, value) in [
        ("report.json", report),
        ("geometry.json", serde_json::to_value(&geometry)?),
        (
            "validation.json",
            serde_json::to_value(&prepared.validation)?,
        ),
        ("statement.json", serde_json::to_value(&prepared.statement)?),
        ("header.json", header_json.unwrap()),
    ] {
        fs::write(output.join(name), serde_json::to_vec_pretty(&value)?)?;
    }
    fs::write(output.join("untraced.proof"), retained.unwrap())?;
    fs::write(output.join("traced.proof"), proof)?;
    println!(
        "{}",
        json!({"completed":true,"output":output,"untraced_samples":3,"diagnostic_proofs":1})
    );
    Ok(())
}
