//! Fixed-key admitted-message comparisons, with optional closed-workload repetition.
use rcs::{
    Statement, Verifier,
    programs::evm::{
        circuit,
        message_proof::MessageProofBridge,
        message_witness::{self, MessageClaim, MessageWitness},
        validate,
    },
    verifier::{Header, Profile, pack_frames},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Instant,
};
#[path = "support/profile.rs"]
mod phase_profile;
#[path = "support/rusage.rs"]
mod rusage;

struct Case {
    label: String,
    statement: Statement,
    header: Option<Header>,
    packed: Vec<u64>,
    validation: Value,
}

type Frames = Vec<Vec<Vec<u64>>>;

/// Same closed-workload repetition as the original EVM scaling benchmark:
/// retain one entry anchor and give every public row a distinct address.
fn repeat_closed(
    statement: &Statement,
    frames: &Frames,
    anchor: usize,
    copies: usize,
) -> (Statement, Frames) {
    assert!((1..=512).contains(&copies));
    assert_eq!(statement.counts[anchor], 1);
    assert_eq!(frames[anchor], vec![vec![0]]);
    assert!(
        statement.public_input.is_empty()
            && statement.initial_ram.is_empty()
            && statement.final_ram.is_empty()
    );
    let public_rows = statement.read_once.len();
    let mut repeated = statement.clone();
    repeated.counts = statement
        .counts
        .iter()
        .enumerate()
        .map(|(component, count)| {
            if component == anchor {
                1
            } else {
                count.checked_mul(copies as u32).unwrap()
            }
        })
        .collect();
    repeated.read_once = (0..copies)
        .flat_map(|_| statement.read_once.iter().cloned())
        .collect();
    let repeated_frames = frames
        .iter()
        .enumerate()
        .map(|(component, rows)| {
            if component == anchor {
                return rows.clone();
            }
            (0..copies)
                .flat_map(|copy| {
                    rows.iter().cloned().map(move |mut frame| {
                        if component > anchor {
                            frame[0] = frame[0].checked_add((copy * public_rows) as u64).unwrap();
                        }
                        frame
                    })
                })
                .collect()
        })
        .collect();
    (repeated, repeated_frames)
}

/// Repetition changes only addresses of adapters with no local equations.
fn check_repetition(
    base: &Frames,
    repeated: &Frames,
    anchor: usize,
    copies: usize,
    public_rows: usize,
) {
    assert_eq!(base.len(), repeated.len());
    for (component, (original, actual)) in base.iter().zip(repeated).enumerate() {
        if component == anchor {
            assert_eq!(original, actual);
            continue;
        }
        assert_eq!(actual.len(), original.len() * copies);
        if original.is_empty() {
            continue;
        }
        for (copy, rows) in actual.chunks_exact(original.len()).enumerate() {
            for (before, after) in original.iter().zip(rows) {
                if component < anchor {
                    assert_eq!(before, after);
                } else {
                    assert_eq!(before.len(), after.len());
                    assert_eq!(&before[1..], &after[1..]);
                    assert_eq!(after[0], before[0] + (copy * public_rows) as u64);
                }
            }
        }
    }
}

fn integer_balance(source: &rcs::Program, statement: &Statement, frames: &Frames) -> bool {
    let tuple_width = source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .max()
        .unwrap();
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    let mut add = |mut tuple: Vec<u64>, count| {
        assert!(tuple.len() <= tuple_width);
        tuple.resize(tuple_width, 0);
        *balance.entry(tuple).or_default() += count;
    };
    for (component, instances) in source.components.iter().zip(frames) {
        for frame in instances {
            for (ports, count) in [(&component.left, 1), (&component.right, -1)] {
                for port in ports {
                    add(
                        port.iter().map(|word| word.evaluate(frame)).collect(),
                        count,
                    );
                }
            }
        }
    }
    add(vec![0, u64::from(source.entry)], 1);
    for (address, row) in statement.read_once.iter().enumerate() {
        add([vec![2, address as u64], row.clone()].concat(), 1);
    }
    balance.values().all(|count| *count == 0)
}

fn required_string<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("missing string {key}"))
}

fn file_path(base: &Path, value: &Value, key: &str) -> Result<PathBuf, String> {
    Ok(base.join(required_string(value, key)?))
}

fn rss_kib() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmHWM:")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
}

fn pcs_layout(header: &Header, proof: &[u8]) -> Value {
    let stack_log = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let lanes = usize::from(*proof.last().expect("nonempty accepted proof"));
    json!({"header_word_bits":header.word_bits,"header_domain_words":1usize<<header.word_bits,
        "pcs_stack_log":stack_log,"pcs_domain_words":1usize<<stack_log,
        "initial_folding_factor":leanvm_verifier::INITIAL_FOLDING_FACTOR,
        "lane_words":lane_words,"written_lanes":lanes,"written_words":lanes*lane_words})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if !(4..=5).contains(&arguments.len()) {
        return Err("SOURCE CASE_MANIFEST OUTPUT_DIR validate|prove [ROUNDS]".into());
    }
    let proving = match arguments[3].as_str() {
        "validate" => false,
        "prove" => true,
        _ => return Err("mode must be validate or prove".into()),
    };
    let rounds: usize = arguments.get(4).map_or("3", String::as_str).parse()?;
    if !(1..=100).contains(&rounds) {
        return Err("rounds must be 1 through 100".into());
    }
    let output = PathBuf::from(&arguments[2]);
    std::fs::create_dir_all(&output)?;
    let manifest_path = PathBuf::from(&arguments[1]);
    let base = manifest_path.parent().unwrap_or(Path::new("."));
    let manifest: Value = serde_json::from_slice(&std::fs::read(&manifest_path)?)?;
    let specifications = manifest["cases"].as_array().ok_or("missing cases array")?;
    if specifications.is_empty() {
        return Err("case list is empty".into());
    }
    let start = Instant::now();
    let (program, names) = circuit::compile(&std::fs::read_to_string(&arguments[0])?, 0)?;
    let compile_ms = start.elapsed().as_secs_f64() * 1000.;
    if manifest["source_components"].as_u64() != Some(names.len() as u64) {
        return Err("source component count differs from manifest".into());
    }
    // The public adapter depends only on the fixed source and schema. Reuse it
    // across all cases, rather than modifying the key for each storage trie.
    let bridge = MessageProofBridge::new(program.source.clone())?;
    assert!(
        bridge
            .source()
            .components
            .iter()
            .skip(bridge.original_components())
            .all(|component| component
                .local_r1cs()
                .is_some_and(|rows| rows.left.is_empty())),
        "repetition requires equation-free anchor and public adapters"
    );
    let setup_profile = phase_profile::Profile::default();
    let start = Instant::now();
    use rcs::verifier::ExperimentalBooleanMatrixEvaluation as MatrixMode;
    let matrix_mode_name = std::env::var("RCS_BOOLEAN_MATRIX_EVALUATION").unwrap_or_else(|_| "selected".to_owned());
    let matrix_mode = match matrix_mode_name.as_str() {
        "selected" => MatrixMode::SelectedRoots,
        "serial" => MatrixMode::SerialLevels,
        "parallel" => MatrixMode::ParallelLevels,
        _ => return Err("RCS_BOOLEAN_MATRIX_EVALUATION must be selected, serial, or parallel".into()),
    };
    let key = if proving {
        let guard = tracing::subscriber::set_default(setup_profile.clone());
        let mut key = Verifier::from_rcs(bridge.source(), Profile::default())?;
        key.set_experimental_boolean_matrix_evaluation(matrix_mode)?;
        drop(guard);
        if format!("{:?}", key.program_id()) != required_string(&manifest, "program_id")? {
            return Err("fixed program ID differs from manifest".into());
        }
        Some(key)
    } else {
        None
    };
    let key_prepare_ms = start.elapsed().as_secs_f64() * 1000.;
    let mut labels = BTreeSet::new();
    let mut cases = Vec::new();
    for specification in specifications {
        let label = required_string(specification, "label")?.to_owned();
        let copies = specification
            .get("copies")
            .map_or(Some(1), Value::as_u64)
            .ok_or("copies must be an integer")?;
        if !(1..=512).contains(&copies) {
            return Err("copies must be 1 through 512".into());
        }
        let copies = copies as usize;
        if label.is_empty()
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            || !labels.insert(label.clone())
        {
            return Err(
                "case labels must be unique, nonempty and use letters/digits/underscore/hyphen"
                    .into(),
            );
        }
        let witness: MessageWitness =
            serde_json::from_slice(&std::fs::read(file_path(base, specification, "witness")?)?)?;
        let claim: MessageClaim =
            serde_json::from_slice(&std::fs::read(file_path(base, specification, "claim")?)?)?;
        if serde_json::to_value(&witness.claim)? != serde_json::to_value(&claim)? {
            return Err(format!("case {label}: witness differs from independent claim").into());
        }
        // This checks actual local equations and the full integer tuple multiset,
        // including the independently specified message roots and public output.
        let start = Instant::now();
        let validation = message_witness::validate(&program, &names, &claim, &witness.frames)?;
        let validate_ms = start.elapsed().as_secs_f64() * 1000.;
        let counts = witness
            .frames
            .iter()
            .map(|frames| u32::try_from(frames.len()))
            .collect::<Result<Vec<_>, _>>()?;
        let base_statement = bridge.statement(&claim, &counts)?;
        let execution_gas = claim
            .admission
            .gas
            .checked_sub(claim.expected.summary.unused_gas)
            .ok_or("unused gas exceeds admission gas")?;
        let summed_gas = execution_gas
            .checked_mul(copies as u64)
            .ok_or("summed gas overflow")?;
        let mut record = json!({"label":label,"copies":copies,"metadata":specification["metadata"],
            "execution_gas":execution_gas,"admitted_gas":claim.admission.gas,
            "summed_execution_gas":summed_gas,
            "total_source_visits":validation.total_visits*copies,
            "total_boolean_rows":validation.boolean_rows*copies,
            "total_boolean_terms":validation.boolean_terms*copies,
            "total_keccak_permutations":validation.keccak_permutations*copies,
            "total_source_port_words":validation.port_words*copies,
            "unused_gas":claim.expected.summary.unused_gas,"validation":validation,
            "validation_ms":validate_ms,"public_rows":base_statement.read_once.len()*copies,
            "source_components":names.len(),"all_components":bridge.source().components.len()});
        let base_frames = bridge.extend_frames(&claim, witness.frames)?;
        let (statement, frames) = if copies == 1 {
            (base_statement, base_frames)
        } else {
            let (statement, frames) = repeat_closed(
                &base_statement,
                &base_frames,
                bridge.original_components(),
                copies,
            );
            check_repetition(
                &base_frames,
                &frames,
                bridge.original_components(),
                copies,
                base_statement.read_once.len(),
            );
            assert!(
                statement
                    .counts
                    .iter()
                    .zip(&frames)
                    .all(|(count, rows)| *count as usize == rows.len())
            );
            assert!(integer_balance(bridge.source(), &statement, &frames));
            record["repetition_validation"] = json!({"base_equations":true,
                "exact_source_clone":true,"unique_public_addresses":true,
                "single_entry_anchor":true,"full_integer_tuple_balance":true});
            (statement, frames)
        };
        let (header, packed) = if let Some(key) = &key {
            if copies == 1 {
                let start = Instant::now();
                validate::local_frames(bridge.source(), &frames)?;
                record["extended_validation_ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
            }
            let start = Instant::now();
            let (header, packed) = pack_frames(key.program(), &frames, vec![])?;
            record["packing_ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
            record["packed_words"] = json!(packed.len());
            (Some(header), packed)
        } else {
            (None, vec![])
        };
        eprintln!("{}", json!({"stage":"validated","case":record}));
        cases.push(Case {
            label,
            statement,
            header,
            packed,
            validation: record,
        });
    }
    let validations: Vec<_> = cases.iter().map(|case| &case.validation).collect();
    std::fs::write(
        output.join("validation.json"),
        serde_json::to_vec_pretty(&validations)?,
    )?;
    if !proving {
        return Ok(());
    }
    let key = key.unwrap();
    let mut schedule = vec![("warmup".to_owned(), 0)];
    for round in 0..rounds {
        for at in 0..cases.len() {
            schedule.push((format!("round{}", round + 1), (at + round) % cases.len()));
        }
    }
    let mut runs = Vec::new();
    for (round, index) in schedule {
        let case = &cases[index];
        let header = case.header.as_ref().unwrap();
        let packed = case.packed.clone(); // ownership/copy is outside proof timing
        let profile = phase_profile::Profile::default();
        let guard = tracing::subscriber::set_default(profile.clone());
        let before = rusage::read();
        let start = Instant::now();
        let proof = key.prove_owned(&case.statement, header, packed)?;
        let prove_ms = start.elapsed().as_secs_f64() * 1000.;
        let resources = rusage::difference(before, rusage::read());
        drop(guard);
        let start = Instant::now();
        if !key.verify(&case.statement, header, &proof) {
            return Err("proof rejected".into());
        }
        let verify_ms = start.elapsed().as_secs_f64() * 1000.;
        let mut changed = case.statement.clone();
        let field = changed
            .read_once
            .get_mut(0)
            .and_then(|row| row.get_mut(1))
            .ok_or("missing public field for negative check")?;
        *field ^= 1;
        if key.verify(&changed, header, &proof) {
            return Err("changed public statement accepted".into());
        }
        let prefix = format!("{round}-{}", case.label);
        std::fs::write(output.join(format!("{prefix}-proof.bin")), &proof)?;
        if round == "round1" {
            std::fs::write(
                output.join(format!("{}-statement.json", case.label)),
                serde_json::to_vec_pretty(&case.statement)?,
            )?;
            std::fs::write(
                output.join(format!("{}-header.json", case.label)),
                serde_json::to_vec_pretty(header)?,
            )?;
        }
        let run = json!({"label":case.label,"round":round,"prove_ms":prove_ms,
            "verify_ms":verify_ms,"accepted":true,"changed_statement_rejected":true,
            "proof_bytes":proof.len(),"pcs":pcs_layout(header,&proof),
            "phase_profile":profile.report(),"rusage":resources,"max_rss_kib":rss_kib()});
        eprintln!("{}", json!({"stage":"proved","run":run}));
        runs.push(run);
        std::fs::write(output.join("runs.json"), serde_json::to_vec_pretty(&runs)?)?;
    }
    let report = json!({"scope":"Complete admitted-message controls. copies>1 repeats closed PermCS workloads with repeated run/allocator origins and fresh public-row addresses; not one larger EVM message, a transaction batch, or a block. Signed transaction admission excluded.",
        "matrix_mode":matrix_mode_name,"matrix_plan":key.experimental_boolean_matrix_plan_statistics(),
        "compile_ms":compile_ms,"key_prepare_ms":key_prepare_ms,
        "program_id":format!("{:?}",key.program_id()),"profile":Profile::default(),
        "protocol_version":rcs::PROTOCOL_VERSION,"log_inv_rate":rcs::programs::evm::message_proof::LOG_INV_RATE,
        "setup_phase_profile":setup_profile.report(),"manifest":manifest,
        "validation":validations,"runs":runs,
        "timing_scope":"Proving only; excludes source/key setup, witness construction/checking, packing, packed clone, verification and negative checks. Spans nest; RSS is cumulative process high-water mark."});
    std::fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}
