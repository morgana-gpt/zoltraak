//! Focused raw single-tiling correctness gate; no timing or EVM admission claim.
//! Build producer with --cfg 'feature="prover"'; consumer needs no prover feature.
#[cfg(feature = "prover")]
#[path = "evm_loop_trace.rs"]
mod trace;

use rcs::{
    K,
    dsl::word::{
        self, Compiled,
        link::Boundary,
        single_tiling::{RawWordProgram, RawWordProof, StockMixedProof},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
#[cfg(feature = "prover")]
type Frames = Vec<Vec<Vec<u64>>>;
const CATALOGUE_SHA: &str = "feb634219afc41b02619c0b723b71331cd81c51e2f953d0a96fbe5819d846f3f";
const ANCHORS: [(&str, &str); 2] = [
    (
        "actual-evm-1.json",
        "151f0031ecb57a318905e9d8a0ef39e2afb22a70411919e3ff81e663ea13863a",
    ),
    (
        "actual-evm-3.json",
        "af857a7e1f9a75242bb43b54ce950806b78f496e826a4ac1401f502af4b222c6",
    ),
];
const ANCHOR_DIR: &str =
    "/home/codex/work/evm-message-proof-artifacts/word-chiplets/single-local-code-mask-v1/result";
fn require(ok: bool, message: &str) -> Outcome<()> {
    if ok {
        Ok(())
    } else {
        Err(message.to_owned().into())
    }
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn save(path: impl AsRef<Path>, value: &impl Serialize) -> Outcome<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
fn expr(name: &str, coefficient: u64, constant: u64) -> Value {
    json!({"constant":constant,"terms":[{"register":name,"coefficient":coefficient}]})
}
fn probe(kind: &str) -> Outcome<Vec<Compiled>> {
    let mut inputs = vec!["a", "b"];
    let mut instructions = vec![];
    let mut outputs = vec![];
    if matches!(kind, "field" | "mixed") {
        instructions.push(json!({"results":[{"name":"native","role":"Native field result"}],
            "operation":{"fieldMul":{"left":expr("a",0xfedcba9876543211,7),"right":expr("b",1,66)}}}));
        outputs.push(expr("native", 3, 13));
    }
    if kind == "bool" {
        instructions.push(
            json!({"results":[{"name":"boolean","role":"Boolean word result"}],
            "operation":{"and64":{"left":expr("a",27,7),"right":expr("b",1,0)}}}),
        );
        outputs.push(expr("boolean", 3, 19));
    }
    if kind == "mixed" {
        instructions.push(json!({"results":[{"name":"boolean","role":"Integer sum"}],
            "operation":{"add64":{"left":expr("a",1,0),"right":expr("b",1,0),"carryOut":false}}}));
        outputs.push(expr("boolean", 3, 19));
    }
    if kind == "aux" {
        inputs.extend(["code0", "code1", "code2", "code3", "index"]);
        instructions.push(
            json!({"results":[{"name":"narrow","role":"Bounded integer product"}],
            "operation":{"narrowMul21":{"left":expr("a",1,0),"right":expr("b",1,0)}}}),
        );
        instructions.push(json!({"results":[{"name":"byte","role":"Selected byte"}],
            "operation":{"codeByte":{"code":(0..4).map(|i|expr(&format!("code{i}"),1,0)).collect::<Vec<_>>(),"index":expr("index",1,0)}}}));
        outputs.extend([expr("narrow", 3, 13), expr("byte", 27, 19)]);
    }
    require(!instructions.is_empty(), "unknown fixed probe")?;
    let mut sent = vec![json!({"constant":42,"terms":[]})];
    sent.extend(outputs);
    let source = json!([{"schemaVersion":2,"name":format!("raw_gate_{kind}"),
        "inputs":inputs.iter().map(|name|json!({"name":name,"role":"Public fixed fixture input"})).collect::<Vec<_>>(),
        "instructions":instructions,"assertions":[],"outputs":[],"sends":[sent],
        "receives":[[{"constant":41,"terms":[]},expr("a",1,0),expr("b",1,0)]],"calls":[],"returns":[]}]);
    Ok(word::compile_library(
        &source.to_string(),
        &BTreeMap::new(),
    )?)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    label: String,
    kind: String,
    indices: Vec<usize>,
    counts: Vec<u32>,
    boundary: Boundary,
    program_id: String,
    stock_program_id: String,
    boolean_ring_claims: usize,
    raw_proof_sha256: String,
    stock_proof_sha256: Option<String>,
    expected_acceptance: bool,
}
fn sources_for(context: &Context, catalogue: &[Compiled]) -> Outcome<Vec<Compiled>> {
    if context.kind == "evm" {
        require(
            !context.indices.is_empty() && context.indices.windows(2).all(|pair| pair[0] < pair[1]),
            "EVM source indices not ordered",
        )?;
        context
            .indices
            .iter()
            .map(|&i| {
                catalogue
                    .get(i)
                    .cloned()
                    .ok_or_else(|| "EVM source index outside catalogue".into())
            })
            .collect()
    } else {
        require(context.indices.is_empty(), "probe has catalogue indices")?;
        probe(&context.kind)
    }
}

#[cfg(feature = "prover")]
fn affine(form: &rcs::word_chiplets::matrix::AffineWord, frame: &[u64]) -> u64 {
    form.terms.iter().fold(form.constant, |value, term| {
        value ^ (K(term.coefficient) * K(frame[term.column as usize])).0
    })
}
#[cfg(feature = "prover")]
fn boundary(sources: &[Compiled], frames: &Frames) -> Boundary {
    let mut out = Boundary::default();
    for (source, rows) in sources.iter().zip(frames) {
        for row in rows {
            out.resources.sends.extend(
                source
                    .receives()
                    .iter()
                    .map(|packet| packet.iter().map(|form| affine(form, row)).collect()),
            );
            out.resources.receives.extend(
                source
                    .sends()
                    .iter()
                    .map(|packet| packet.iter().map(|form| affine(form, row)).collect()),
            );
        }
    }
    out
}
#[cfg(feature = "prover")]
fn projection(program: &RawWordProgram, frames: &Frames) -> Outcome<Value> {
    let locals = program.stock_reference().lowered_locals();
    let mut code = 0;
    let mut narrow = 0;
    for (local, rows) in locals.iter().zip(frames) {
        let originals = local
            .backend_to_original()
            .iter()
            .filter_map(|column| *column)
            .collect::<std::collections::BTreeSet<_>>();
        require(
            originals.len() == local.original_to_backend().len(),
            "projection omits or duplicates a source column",
        )?;
        require(
            originals.iter().copied().eq(0..originals.len() as u32),
            "projection source column range",
        )?;
        for aux in &local.backend_auxiliary_projections {
            match &aux.kind {
                word::single_local::BackendAuxiliaryKind::CodeByteMux { .. } => code += 1,
                word::single_local::BackendAuxiliaryKind::Narrow21Product { .. } => narrow += 1,
            }
        }
        for frame in rows {
            require(
                local.restore_frame(&local.project_frame(frame)?)? == *frame,
                "source/backend restoration differs",
            )?;
        }
    }
    Ok(
        json!({"source_backend_restore_exact":true,"CodeByte_backend_words":code,"Narrow21_backend_words":narrow}),
    )
}
#[cfg(feature = "prover")]
fn record(
    out: &Path,
    label: &str,
    kind: &str,
    indices: Vec<usize>,
    counts: Vec<u32>,
    boundary: Boundary,
    program: &RawWordProgram,
    proof: RawWordProof,
    expected: bool,
    stock: Option<StockMixedProof>,
) -> Outcome<Context> {
    require(
        program.verify(&proof) == expected,
        &format!("raw acceptance differs: {label}"),
    )?;
    let raw = serde_json::to_vec(&proof)?;
    fs::write(out.join(format!("{label}.raw.json")), &raw)?;
    let stock_sha = if let Some(proof) = stock {
        require(
            program.stock_reference().verify(&proof),
            "stock positive proof rejected",
        )?;
        require(
            !program.verify(&RawWordProof {
                bytes: proof.bytes.clone(),
            }),
            "raw accepted stock format",
        )?;
        let raw_proof: RawWordProof = serde_json::from_slice(&raw)?;
        require(
            !program.stock_reference().verify(&StockMixedProof {
                header: proof.header.clone(),
                bytes: raw_proof.bytes,
            }),
            "stock accepted raw format",
        )?;
        let bytes = serde_json::to_vec(&proof)?;
        fs::write(out.join(format!("{label}.stock.json")), &bytes)?;
        Some(sha(&bytes))
    } else {
        None
    };
    let mut trailing: RawWordProof = serde_json::from_slice(&raw)?;
    trailing.bytes.push(1);
    if expected {
        require(
            !program.verify(&trailing),
            "raw accepted trailing proof byte",
        )?;
    }
    eprintln!(
        "{}",
        json!({"event":"checked","label":label,"expected_acceptance":expected,"matched":true,"proof_bytes":proof.bytes.len()})
    );
    Ok(Context {
        label: label.into(),
        kind: kind.into(),
        indices,
        counts,
        boundary,
        program_id: format!("{:?}", program.program_id()),
        stock_program_id: format!("{:?}", program.stock_reference().verifier().program_id()),
        boolean_ring_claims: program.boolean_ring_claims(),
        raw_proof_sha256: sha(&raw),
        stock_proof_sha256: stock_sha,
        expected_acceptance: expected,
    })
}
#[cfg(feature = "prover")]
fn reject_local(
    out: &Path,
    label: &str,
    kind: &str,
    sources: &[Compiled],
    counts: &[u32],
    frames: &Frames,
    name: &str,
) -> Outcome<Context> {
    let mut bad = frames.clone();
    let column = sources[0]
        .layout()
        .iter()
        .find(|word| word.name.as_deref() == Some(name))
        .ok_or("negative named result missing")?
        .column as usize;
    bad[0][0][column] ^= 1;
    let public = boundary(sources, &bad);
    let program = RawWordProgram::new(sources, counts, &public, 1)?;
    let proof = program.prove(&bad)?;
    record(
        out,
        label,
        kind,
        vec![],
        counts.to_vec(),
        public,
        &program,
        proof,
        false,
        None,
    )
}

#[cfg(feature = "prover")]
fn produce(catalogue: &[Compiled], out: &Path) -> Outcome<()> {
    require(!out.exists(), "fresh gate output required")?;
    fs::create_dir_all(out)?;
    let mut contexts = vec![];
    let mut details = vec![];
    for (label, kind, count, rings) in [
        ("field1", "field", 1, 0),
        ("field0", "field", 0, 0),
        ("bool3", "bool", 3, 1),
        ("mixed65", "mixed", 65, 1),
        ("aux1", "aux", 1, 1),
    ] {
        let sources = probe(kind)?;
        let mut frames = vec![vec![]];
        for i in 0..count {
            let input = if kind == "aux" {
                vec![
                    (1 << 21) - 1,
                    (1 << 20) + 17,
                    0x0706050403020100,
                    0x0f0e0d0c0b0a0908,
                    0x1716151413121110,
                    0x1f1e1d1c1b1a1918,
                    29,
                ]
            } else {
                vec![5 + u64::from(i), 7 + 2 * u64::from(i)]
            };
            frames[0].push(sources[0].generate(&input)?.frame);
        }
        let public = boundary(&sources, &frames);
        let counts = vec![count];
        let program = RawWordProgram::new(&sources, &counts, &public, 1)?;
        require(
            program.boolean_ring_claims() == rings,
            "native-only/Boolean mode classifier differs",
        )?;
        let shape = projection(&program, &frames)?;
        if kind == "aux" {
            require(
                shape["CodeByte_backend_words"] == 4 && shape["Narrow21_backend_words"] == 14,
                "backend auxiliary shape differs",
            )?;
        }
        let proof = program.prove(&frames)?;
        let stock = if kind == "mixed" {
            Some(program.stock_reference().prove(&frames)?)
        } else {
            None
        };
        contexts.push(record(
            out,
            label,
            kind,
            vec![],
            counts.clone(),
            public.clone(),
            &program,
            proof,
            true,
            stock,
        )?);
        details.push(json!({"label":label,"counts":counts,"projection":shape,"boolean_ring_claims":rings,
            "raw_primary_words":program.primary_word_count(),"packet_challenges":"existing full E transcript; nonunit K-affine packet fields"}));
        if kind == "field" && count == 1 {
            contexts.push(reject_local(
                out,
                "bad-native",
                "field",
                &sources,
                &counts,
                &frames,
                "native",
            )?);
        }
        if kind == "bool" {
            contexts.push(reject_local(
                out,
                "bad-boolean",
                "bool",
                &sources,
                &counts,
                &frames,
                "boolean",
            )?);
        }
        if kind == "mixed" {
            contexts.push(reject_local(
                out,
                "bad-mixed-native",
                "mixed",
                &sources,
                &counts,
                &frames,
                "native",
            )?);
            contexts.push(reject_local(
                out,
                "bad-mixed-boolean",
                "mixed",
                &sources,
                &counts,
                &frames,
                "boolean",
            )?);
            let mut changed = public.clone();
            changed.resources.receives[0][1] ^= 1;
            let wrong = RawWordProgram::new(&sources, &counts, &changed, 1)?;
            let false_proof = wrong.prove(&frames)?;
            contexts.push(record(
                out,
                "bad-public-packet",
                "mixed",
                vec![],
                counts.clone(),
                changed,
                &wrong,
                false_proof,
                false,
                None,
            )?);
            let mut changed = public.clone();
            changed.resources.receives[0].push(0);
            let wrong = RawWordProgram::new(&sources, &counts, &changed, 1)?;
            let false_proof = wrong.prove(&frames)?;
            contexts.push(record(
                out,
                "bad-packet-arity",
                "mixed",
                vec![],
                counts.clone(),
                changed,
                &wrong,
                false_proof,
                false,
                None,
            )?);
            let wrong = RawWordProgram::new(&sources, &[64], &public, 1)?;
            let saved: RawWordProof =
                serde_json::from_slice(&fs::read(out.join(format!("{label}.raw.json")))?)?;
            require(
                !wrong.verify(&saved),
                "changed count accepted an existing proof",
            )?;
            details.push(json!({"changed_count_existing_proof_rejected":true,"producer_not_called_for_wrong_count":true}));
        }
        if kind == "aux" {
            contexts.push(reject_local(
                out,
                "bad-narrow",
                "aux",
                &sources,
                &counts,
                &frames,
                "narrow",
            )?);
            contexts.push(reject_local(
                out,
                "bad-CodeByte",
                "aux",
                &sources,
                &counts,
                &frames,
                "byte",
            )?);
        }
    }
    for (position, iterations) in [1, 3].into_iter().enumerate() {
        let mut witness = trace::generate(catalogue, iterations, 19)?;
        let indices = witness
            .frames
            .iter()
            .enumerate()
            .filter_map(|(i, rows)| (!rows.is_empty()).then_some(i))
            .collect::<Vec<_>>();
        let sources = indices
            .iter()
            .map(|&i| catalogue[i].clone())
            .collect::<Vec<_>>();
        let mut frames = indices
            .iter()
            .map(|&i| std::mem::take(&mut witness.frames[i]))
            .collect::<Frames>();
        let counts = frames
            .iter()
            .map(|rows| u32::try_from(rows.len()))
            .collect::<Result<Vec<_>, _>>()?;
        let program = RawWordProgram::new(&sources, &counts, &witness.boundary, 1)?;
        let shape = projection(&program, &frames)?;
        require(
            shape["CodeByte_backend_words"]
                .as_u64()
                .is_some_and(|n| n > 0),
            "actual loop did not use CodeByte lowering",
        )?;
        let stock = program.stock_reference().prove(&frames)?;
        let anchor = fs::read(Path::new(ANCHOR_DIR).join(ANCHORS[position].0))?;
        require(
            sha(&anchor) == ANCHORS[position].1,
            "retained stock anchor hash differs",
        )?;
        let old: StockMixedProof = serde_json::from_slice(&anchor)?;
        require(
            program.stock_reference().verify(&old)
                && old.bytes == stock.bytes
                && serde_json::to_value(&old.header)? == serde_json::to_value(&stock.header)?,
            "stock actual-loop stream changed",
        )?;
        let proof = program.prove(&frames)?;
        let label = format!("evm{iterations}");
        contexts.push(record(
            out,
            &label,
            "evm",
            indices.clone(),
            counts.clone(),
            witness.boundary.clone(),
            &program,
            proof,
            true,
            Some(stock),
        )?);
        details.push(json!({"label":label,"opcode_visits":witness.opcode_visits,"gas_used":witness.gas_used,
            "opcode_counts":witness.opcode_counts,"selected_names":sources.iter().map(|s|&s.source().name).collect::<Vec<_>>(),
            "final_result":witness.final_result,"projection":shape,"retained_stock_anchor_sha256":ANCHORS[position].1}));
        if iterations == 1 {
            let add = sources
                .iter()
                .position(|s| s.source().name == "opcode_ADD_0x01_variant_1")
                .ok_or("actual ADD source absent")?;
            let result = sources[add]
                .layout()
                .iter()
                .find(|w| w.name.as_deref() == Some("arithmetic_result_0"))
                .ok_or("actual ADD result absent")?
                .column as usize;
            frames[add][0][result] ^= 1;
            let bad = program.prove(&frames)?;
            contexts.push(record(
                out,
                "bad-actual-ADD",
                "evm",
                indices,
                counts,
                witness.boundary,
                &program,
                bad,
                false,
                None,
            )?);
        }
    }
    require(
        contexts.len() == 16 && contexts.iter().filter(|c| c.expected_acceptance).count() == 7,
        "focused case population differs",
    )?;
    save(out.join("public-contexts.json"), &contexts)?;
    let report = json!({"scope":"raw single-tiling endpoint functional gate plus existing conditional WordDSL loop; no transaction/state admission",
        "catalogue_sha256":CATALOGUE_SHA,"public_contexts_sha256":sha(&fs::read(out.join("public-contexts.json"))?),
        "positive_proofs":7,"emitted_false_proofs":contexts.iter().filter(|c|!c.expected_acceptance).count(),
        "all_expected_acceptance_matched":true,"trailing_and_cross_mode_controls":true,
        "details":details,"frames_written":false,"timing_measured":false,"performance_claimed":false,
        "full_E_packet_policy":"unchanged transcript field E; affine packet fixtures use nonunit coefficients",
        "distinguished_accelerators_tested":false});
    save(out.join("report.json"), &report)?;
    println!("{report}");
    Ok(())
}

fn consume(catalogue: &[Compiled], producer: &Path, expected_sha: &str, out: &Path) -> Outcome<()> {
    require(!out.exists(), "fresh consumer output required")?;
    let bytes = fs::read(producer.join("public-contexts.json"))?;
    require(sha(&bytes) == expected_sha, "public-context pin mismatch")?;
    let contexts: Vec<Context> = serde_json::from_slice(&bytes)?;
    require(
        contexts.len() == 16
            && contexts.iter().filter(|c| c.expected_acceptance).count() == 7
            && contexts
                .iter()
                .map(|c| &c.label)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == contexts.len(),
        "consumer case population differs",
    )?;
    let mut checked = vec![];
    for context in &contexts {
        require(
            !context.label.is_empty()
                && context
                    .label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
            "unsafe case filename",
        )?;
        let sources = sources_for(context, catalogue)?;
        let program = RawWordProgram::new(&sources, &context.counts, &context.boundary, 1)?;
        require(
            format!("{:?}", program.program_id()) == context.program_id
                && format!("{:?}", program.stock_reference().verifier().program_id())
                    == context.stock_program_id
                && program.boolean_ring_claims() == context.boolean_ring_claims,
            "consumer key/count/boundary/mode reconstruction differs",
        )?;
        let raw = fs::read(producer.join(format!("{}.raw.json", context.label)))?;
        require(
            sha(&raw) == context.raw_proof_sha256,
            "raw proof hash differs",
        )?;
        let proof: RawWordProof = serde_json::from_slice(&raw)?;
        require(
            program.verify(&proof) == context.expected_acceptance,
            "consumer raw acceptance differs",
        )?;
        if context.expected_acceptance {
            let mut bad = proof.clone();
            bad.bytes.push(1);
            require(!program.verify(&bad), "consumer accepted trailing bytes")?;
        }
        if let Some(hash) = &context.stock_proof_sha256 {
            let bytes = fs::read(producer.join(format!("{}.stock.json", context.label)))?;
            require(sha(&bytes) == *hash, "stock proof hash differs")?;
            let stock: StockMixedProof = serde_json::from_slice(&bytes)?;
            require(
                program.stock_reference().verify(&stock),
                "consumer stock anchor rejects",
            )?;
            require(
                !program.verify(&RawWordProof {
                    bytes: stock.bytes.clone(),
                }) && !program.stock_reference().verify(&StockMixedProof {
                    header: stock.header,
                    bytes: proof.bytes,
                }),
                "consumer cross-mode accepted",
            )?;
        }
        checked.push(
            json!({"label":context.label,"expected":context.expected_acceptance,"matched":true}),
        );
    }
    fs::create_dir_all(out)?;
    let report = json!({"scope":"reconstructed raw/stock keys and public count/boundary contexts; no witness/prover",
        "public_contexts_sha256":expected_sha,"catalogue_sha256":CATALOGUE_SHA,"cases":checked,
        "frames_loaded":false,"witness_generation_invoked":false,"prover_invoked":false,"timing_measured":false});
    save(out.join("report.json"), &report)?;
    println!("{report}");
    Ok(())
}
fn main() -> Outcome<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    require(
        matches!(
            args.first().map(String::as_str),
            Some("--produce" | "--consume")
        ),
        "--produce CATALOGUE FRESH_OUTPUT or --consume CATALOGUE PRODUCER_DIR CONTEXT_SHA FRESH_OUTPUT",
    )?;
    let catalogue = fs::read(args.get(1).ok_or("catalogue missing")?)?;
    require(sha(&catalogue) == CATALOGUE_SHA, "catalogue pin mismatch")?;
    let all = word::compile_library(std::str::from_utf8(&catalogue)?, &BTreeMap::new())?;
    if args[0] == "--consume" {
        require(args.len() == 5, "consumer argument arity")?;
        consume(&all, Path::new(&args[2]), &args[3], Path::new(&args[4]))
    } else {
        require(args.len() == 3, "producer argument arity")?;
        #[cfg(feature = "prover")]
        {
            parallel::set_num_threads(4);
            parallel::init();
            produce(&all, Path::new(&args[2]))
        }
        #[cfg(not(feature = "prover"))]
        {
            Err("producer mode requires the prover feature; this binary is consumer-only".into())
        }
    }
}
