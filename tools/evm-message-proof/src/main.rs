//! Native proof/verify for an independently typed admitted-message claim.
use rcs::{
    Verifier,
    programs::evm::{
        circuit,
        message_proof::{self, MessageProofBridge},
        message_witness::{MessageClaim, MessageWitness},
    },
    verifier::{Profile, pack_frames},
};
#[path = "../../../examples/support/profile.rs"]
mod phase_profile;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{path::PathBuf, time::Instant};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    version: u32,
    source_counts: Vec<u32>,
}
fn rss_kib() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmHWM:")
                .and_then(|x| x.split_whitespace().next()?.parse().ok())
        })
}
fn build_profile() -> serde_json::Value {
    json!({"profile":env!("EVM_PROOF_PROFILE"),"opt_level":env!("EVM_PROOF_OPT_LEVEL"),"debug":env!("EVM_PROOF_DEBUG"),"target":env!("EVM_PROOF_TARGET"),"target_features":env!("EVM_PROOF_CARGO_CFG_TARGET_FEATURE"),"encoded_rustflags":env!("EVM_PROOF_CARGO_ENCODED_RUSTFLAGS"),"rayon_threads":rayon::current_num_threads(),"backend_threads":parallel::num_threads(),"rayon_num_threads_env":std::env::var("RAYON_NUM_THREADS").ok()})
}
fn pcs_layout(
    header: &rcs::verifier::Header,
    proof: &[u8],
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let stack_log = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written_lanes = usize::from(*proof.last().ok_or("empty proof")?);
    Ok(
        json!({"header_word_bits":header.word_bits,"header_domain_words":1usize<<header.word_bits,"pcs_stack_log":stack_log,"pcs_domain_words":1usize<<stack_log,"initial_folding_factor":leanvm_verifier::INITIAL_FOLDING_FACTOR,"lane_words":lane_words,"written_lanes":written_lanes,"written_words":written_lanes*lane_words}),
    )
}
fn ceil_log(n: usize) -> u32 {
    if n <= 1 {
        0
    } else {
        usize::BITS - (n - 1).leading_zeros()
    }
}
fn layout(
    bridge: &MessageProofBridge,
    backend: &rcs::verifier::Program,
    names: &[String],
    counts: &[u32],
) -> serde_json::Value {
    use rcs::description::Relation;
    let mut labels = names.to_vec();
    labels.push("message_proof_entry".to_owned());
    labels.extend(
        bridge
            .transport_names()
            .map(|name| format!("message_proof_{name}")),
    );
    let shape = &backend.shape;
    let (matrix_description, matrix_root) = backend.matrices.description();
    let tuple_bits = ceil_log(shape.tuple_words as usize);
    let mut input = Vec::new();
    let mut output = Vec::new();
    let mut tuple = Vec::new();
    let mut max_input = 0;
    let mut max_output = 0;
    for (id, c) in bridge.source().components.iter().enumerate() {
        let input_span = match c.relation {
            Relation::Keccak => 4096 + 1600,
            Relation::MixedR1cs { boolean_words, .. } => {
                boolean_words as usize * 64 + (c.witness_words - boolean_words) as usize
            }
            Relation::FieldR1cs { .. } | Relation::Mul256 => c.witness_words as usize,
            _ => c.witness_words as usize * 64,
        };
        let port_span = c.left.len().max(c.right.len()) << tuple_bits;
        let row_span = c
            .local_r1cs()
            .map_or(0, |r| r.left.len())
            .max(match &c.relation {
                Relation::FieldR1cs { rows } | Relation::MixedR1cs { rows, .. } => rows.len(),
                _ => 0,
            });
        let output_span = port_span.max(row_span);
        max_input = max_input.max(input_span);
        max_output = max_output.max(output_span);
        let item = |span| json!({"id":id,"name":labels[id],"span":span,"visits":counts[id]});
        if ceil_log(input_span) == u32::from(shape.input_bits) {
            input.push(item(input_span));
        }
        if ceil_log(output_span) == u32::from(shape.output_bits) {
            output.push(item(output_span));
        }
        let words = c
            .left
            .iter()
            .chain(&c.right)
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        if words == shape.tuple_words as usize {
            tuple.push(item(words));
        }
    }
    json!({"matrix_representation":"recursive_tensor","matrix_nodes":matrix_description.node_count(),"matrix_patches":matrix_description.patch_count(),"matrix_root":matrix_root.index(),"input_bits":shape.input_bits,"output_bits":shape.output_bits,"tuple_bits":tuple_bits,"tuple_words":shape.tuple_words,"component_bits":ceil_log(shape.components.len()),"input_max_span":max_input,"output_max_span":max_output,"recomputed_axes_match":ceil_log(max_input)==u32::from(shape.input_bits)&&ceil_log(max_output)==u32::from(shape.output_bits),"input_axis_components":input,"output_axis_components":output,"tuple_max_components":tuple})
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 || !matches!(args[0].as_str(), "prove" | "verify") {
        return Err("usage: evm-message-proof prove SOURCE.json MESSAGE_WITNESS.json OUT_DIR | verify SOURCE.json INDEPENDENT_CLAIM.json OUT_DIR".into());
    }
    let started = Instant::now();
    let source_json = std::fs::read_to_string(&args[1])?;
    let (program, names) = circuit::compile(&source_json, 0)?;
    drop(source_json);
    let compile_ms = started.elapsed().as_secs_f64() * 1000.;
    let directory = PathBuf::from(&args[3]);
    if args[0] == "verify" {
        // The verifier's claim and source are independent arguments. No public
        // packet vector, memory boundary or serialized Statement is accepted.
        let claim: MessageClaim = serde_json::from_slice(&std::fs::read(&args[2])?)?;
        let metadata: Metadata =
            serde_json::from_slice(&std::fs::read(directory.join("metadata.json"))?)?;
        if metadata.version != 1 {
            return Err("unsupported message-proof metadata version".into());
        }
        let bridge = MessageProofBridge::new(program.source)?;
        let statement = bridge.statement(&claim, &metadata.source_counts)?;
        let header: rcs::verifier::Header =
            serde_json::from_slice(&std::fs::read(directory.join("header.json"))?)?;
        let proof = std::fs::read(directory.join("proof.bin"))?;
        let key = Verifier::new(rcs::verifier::Program::from_rcs(
            bridge.source(),
            Profile::default(),
        )?);
        let start = Instant::now();
        if !key.verify(&statement, &header, &proof) {
            return Err("native admitted-message proof rejected".into());
        }
        println!(
            "{}",
            json!({"accepted":true,"run":claim.admission.run,"source_components":bridge.original_components(),"adapter_components":bridge.source().components.len()-bridge.original_components(),"public_rows":statement.read_once.len(),"proof_bytes":proof.len(),"compile_ms":compile_ms,"verify_ms":start.elapsed().as_secs_f64()*1000.,"max_rss_kib":rss_kib(),"pcs":pcs_layout(&header,&proof)?,"build":build_profile(),"layout":layout(&bridge,key.program(),&names,&statement.counts)})
        );
        return Ok(());
    }
    let witness: MessageWitness = serde_json::from_slice(&std::fs::read(&args[2])?)?;
    let claim_json = serde_json::to_vec_pretty(&witness.claim)?;
    let metadata = Metadata {
        version: 1,
        source_counts: witness
            .frames
            .iter()
            .map(|f| u32::try_from(f.len()))
            .collect::<Result<Vec<_>, _>>()?,
    };
    let start = Instant::now();
    let prepared = message_proof::prepare(program, &names, witness)?;
    eprintln!(
        "{}",
        json!({"stage":"validated","source_visits":prepared.validation.total_visits,"public_rows":prepared.statement.read_once.len(),"source_width":prepared.bridge.tuple_width(),"transport_widths":prepared.bridge.source().components[prepared.bridge.original_components()..].iter().map(|c|c.witness_words).collect::<Vec<_>>()})
    );
    let spans = phase_profile::Profile::default();
    let traced = std::env::var("EVM_MESSAGE_PROOF_TRACE").is_ok_and(|value| value == "1");
    let tracing_guard = traced.then(|| tracing::subscriber::set_default(spans.clone()));
    let key_started = Instant::now();
    let mut key = Verifier::from_rcs(prepared.bridge.source(), Profile::default())?;
    use rcs::verifier::ExperimentalBooleanMatrixEvaluation as MatrixEvaluation;
    let matrix_evaluation_name = std::env::var("RCS_BOOLEAN_MATRIX_EVALUATION")
        .unwrap_or_else(|_| "parallel".to_owned());
    let matrix_evaluation = match matrix_evaluation_name.as_str() {
        "selected" => MatrixEvaluation::SelectedRoots,
        "serial" => MatrixEvaluation::SerialLevels,
        "parallel" => MatrixEvaluation::ParallelLevels,
        _ => return Err("RCS_BOOLEAN_MATRIX_EVALUATION must be selected, serial, or parallel".into()),
    };
    key.set_experimental_boolean_matrix_evaluation(matrix_evaluation)?;
    let key_prepare_ms = key_started.elapsed().as_secs_f64() * 1000.;
    let (header, packed) = pack_frames(key.program(), &prepared.frames, vec![])?;
    let packed_words = packed.len();
    let prepare_ms = start.elapsed().as_secs_f64() * 1000.;
    eprintln!(
        "{}",
        json!({"stage":"proving","packed_words":packed_words,"tiles":header.tiles.len(),"word_bits":header.word_bits,"key_prepare_ms":key_prepare_ms,"matrix_evaluation":matrix_evaluation_name,"matrix_plan":key.experimental_boolean_matrix_plan_statistics()})
    );
    let start = Instant::now();
    let proof = key.prove_owned(&prepared.statement, &header, packed)?;
    drop(tracing_guard);
    let prove_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    if !key.verify(&prepared.statement, &header, &proof) {
        return Err("generated admitted-message proof rejected".into());
    }
    let verify_ms = start.elapsed().as_secs_f64() * 1000.;
    std::fs::create_dir_all(&directory)?;
    // Statement is an inspection artifact only. Verification always derives it
    // again from its independent typed claim and count metadata.
    std::fs::write(directory.join("claim.json"), claim_json)?;
    std::fs::write(
        directory.join("metadata.json"),
        serde_json::to_vec_pretty(&metadata)?,
    )?;
    std::fs::write(
        directory.join("statement.json"),
        serde_json::to_vec_pretty(&prepared.statement)?,
    )?;
    std::fs::write(
        directory.join("header.json"),
        serde_json::to_vec_pretty(&header)?,
    )?;
    std::fs::write(directory.join("proof.bin"), &proof)?;
    let report = json!({"accepted":true,"run":prepared.validation.run,"source_components":prepared.bridge.original_components(),"adapter_components":prepared.bridge.source().components.len()-prepared.bridge.original_components(),"source_width":prepared.bridge.tuple_width(),"public_rows":prepared.statement.read_once.len(),"adapter_visits":prepared.statement.read_once.len()+1,"adapter_witness_words":prepared.bridge.source().components.iter().zip(&prepared.statement.counts).skip(prepared.bridge.original_components()).map(|(c,n)|c.witness_words as usize*(*n as usize)).sum::<usize>(),"packed_words":packed_words,"tiles":header.tiles.len(),"word_bits":header.word_bits,"proof_bytes":proof.len(),"compile_ms":compile_ms,"prepare_ms":prepare_ms,"key_prepare_ms":key_prepare_ms,"prove_ms":prove_ms,"verify_ms":verify_ms,"max_rss_kib":rss_kib(),"message":prepared.validation,"program_id":format!("{:?}",key.program_id()),"pcs":pcs_layout(&header,&proof)?,"build":build_profile(),"profile":Profile::default(),"protocol_version":rcs::PROTOCOL_VERSION,"log_inv_rate":message_proof::LOG_INV_RATE,"matrix_evaluation":matrix_evaluation_name,"matrix_plan":key.experimental_boolean_matrix_plan_statistics(),"layout":layout(&prepared.bridge,key.program(),&names,&prepared.statement.counts),"phase_profile":if traced{spans.report()}else{serde_json::Value::Null}});
    std::fs::write(
        directory.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
