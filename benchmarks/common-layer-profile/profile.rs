//! Fixed-key closed PermCS workload repetition, not an EVM transaction batch.
//! Allocator/run origins deliberately repeat; only public read-once addresses
//! are fresh. The one backend entry anchor is never repeated.
use rcs::{
    Statement, Verifier,
    programs::evm::{
        circuit, message_proof,
        message_witness::{MessageClaim, MessageWitness},
        validate,
    },
    verifier::{Profile, pack_frames},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};
#[path = "support/profile.rs"]
mod phase_profile;
#[path = "support/rusage.rs"]
mod rusage;

type Frames = Vec<Vec<Vec<u64>>>;
const BASELINE_ID: &str = "Digest([64, 70, 39, 235, 30, 12, 163, 169, 210, 166, 45, 195, 253, 74, 23, 217, 21, 200, 190, 167, 78, 213, 232, 235, 181, 124, 221, 89, 138, 109, 145, 31])";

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

fn repeat_closed(
    base: &Statement,
    frames: &Frames,
    anchor: usize,
    copies: usize,
) -> (Statement, Frames) {
    assert!((1..=2048).contains(&copies));
    assert_eq!(base.counts[anchor], 1);
    assert_eq!(frames[anchor], vec![vec![0]]);
    assert!(
        base.public_input.is_empty() && base.initial_ram.is_empty() && base.final_ram.is_empty()
    );
    let mut statement = base.clone();
    statement.counts = base
        .counts
        .iter()
        .enumerate()
        .map(|(id, n)| {
            if id == anchor {
                1
            } else {
                n.checked_mul(copies as u32).unwrap()
            }
        })
        .collect();
    statement.read_once = (0..copies)
        .flat_map(|_| base.read_once.iter().cloned())
        .collect();
    let result = frames
        .iter()
        .enumerate()
        .map(|(id, rows)| {
            if id == anchor {
                return rows.clone();
            }
            (0..copies)
                .flat_map(|copy| {
                    rows.iter().cloned().map(move |mut row| {
                        if id > anchor {
                            row[0] = row[0]
                                .checked_add((copy * base.read_once.len()) as u64)
                                .unwrap();
                        }
                        row
                    })
                })
                .collect()
        })
        .collect();
    (statement, result)
}

/// Source constraints were checked by prepare. Repetition changes only the
/// schema adapters' address word, and these adapters have no local equations.
fn check_clone_construction(
    base: &Frames,
    frames: &Frames,
    anchor: usize,
    copies: usize,
    rows: usize,
) {
    assert_eq!(base.len(), frames.len());
    for (id, (original, repeated)) in base.iter().zip(frames).enumerate() {
        if id == anchor {
            assert_eq!(original, repeated);
            continue;
        }
        assert_eq!(repeated.len(), original.len() * copies);
        if original.is_empty() {
            continue;
        }
        for (copy, chunk) in repeated.chunks_exact(original.len()).enumerate() {
            for (before, after) in original.iter().zip(chunk) {
                if id < anchor {
                    assert_eq!(before, after);
                } else {
                    assert_eq!(before.len(), after.len());
                    assert_eq!(&before[1..], &after[1..]);
                    assert_eq!(after[0], before[0] + (copy * rows) as u64);
                }
            }
        }
    }
}

/// Direct integer multiset equality, including the actual backend boundaries.
fn balanced(source: &rcs::Program, statement: &Statement, frames: &Frames) -> rcs::Result<bool> {
    let width = source
        .components
        .iter()
        .flat_map(|c| c.left.iter().chain(&c.right))
        .map(Vec::len)
        .max()
        .unwrap();
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    let mut add = |mut tuple: Vec<u64>, count| {
        assert!(tuple.len() <= width);
        tuple.resize(width, 0);
        *balance.entry(tuple).or_default() += count;
    };
    for (component, instances) in source.components.iter().zip(frames) {
        for frame in instances {
            for (ports, delta) in [(&component.left, 1), (&component.right, -1)] {
                for tuple in ports {
                    add(
                        tuple.iter().map(|word| word.evaluate(frame)).collect(),
                        delta,
                    );
                }
            }
        }
    }
    add(vec![0, u64::from(source.entry)], 1);
    for (address, row) in statement.read_once.iter().enumerate() {
        add([vec![2, address as u64], row.clone()].concat(), 1);
    }
    Ok(balance.values().all(|&count| count == 0))
}

fn pcs_layout(header: &rcs::verifier::Header, proof: &[u8]) -> Value {
    let stack_log = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written_lanes = usize::from(*proof.last().unwrap());
    json!({"header_word_bits":header.word_bits,"header_domain_words":1usize << header.word_bits,
        "pcs_stack_log":stack_log,"pcs_domain_words":1usize << stack_log,
        "initial_folding_factor":leanvm_verifier::INITIAL_FOLDING_FACTOR,
        "lane_words":lane_words,"written_lanes":written_lanes,"written_words":written_lanes*lane_words})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if !(5..=7).contains(&args.len()) {
        return Err(
            "SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR validate|prove [COPIES_CSV] [ROUNDS]"
                .into(),
        );
    }
    let proving = match args[4].as_str() {
        "validate" => false,
        "prove" => true,
        _ => return Err("mode must be validate or prove".into()),
    };
    let multipliers = args
        .get(5)
        .map_or("1,2,3,4", String::as_str)
        .split(',')
        .map(str::parse::<usize>)
        .collect::<Result<Vec<_>, _>>()?;
    if multipliers.is_empty()
        || multipliers.iter().any(|n| !(1..=2048).contains(n))
        || multipliers
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != multipliers.len()
    {
        return Err("multipliers must be distinct integers from 1 through 2048".into());
    }
    let rounds = args.get(6).map_or("3", String::as_str).parse::<usize>()?;
    if !(1..=100).contains(&rounds) {
        return Err("rounds must be from 1 through 100".into());
    }
    let out = PathBuf::from(&args[3]);
    std::fs::create_dir_all(&out)?;
    let start = Instant::now();
    let (program, names) = circuit::compile(&std::fs::read_to_string(&args[0])?, 0)?;
    let compile_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(names.len(), 985, "frozen baseline source table changed");
    let witness: MessageWitness = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let independent_claim: MessageClaim = serde_json::from_slice(&std::fs::read(&args[2])?)?;
    assert_eq!(
        serde_json::to_value(&witness.claim)?,
        serde_json::to_value(&independent_claim)?
    );
    let prepared = message_proof::prepare(program, &names, witness)?;
    let anchor = prepared.bridge.original_components();
    assert_eq!(prepared.validation.total_visits, 445);
    assert_eq!(prepared.validation.keccak_permutations, 17);
    assert_eq!(prepared.statement.read_once.len(), 35);
    let source_counts = &prepared.statement.counts[..anchor];
    let base = prepared
        .bridge
        .statement(&independent_claim, source_counts)?;
    assert_eq!(base, prepared.statement);
    assert!(
        prepared
            .bridge
            .source()
            .components
            .iter()
            .skip(anchor + 1)
            .all(|component| {
                component
                    .local_r1cs()
                    .is_some_and(|rows| rows.left.is_empty())
            })
    );
    let setup_phases = phase_profile::Profile::default();
    let start = Instant::now();
    use rcs::verifier::ExperimentalBooleanMatrixEvaluation as MatrixMode;
    let matrix_mode_name =
        std::env::var("RCS_BOOLEAN_MATRIX_EVALUATION").unwrap_or_else(|_| "selected".to_owned());
    let matrix_mode = match matrix_mode_name.as_str() {
        "selected" => MatrixMode::SelectedRoots,
        "serial" => MatrixMode::SerialLevels,
        "parallel" => MatrixMode::ParallelLevels,
        _ => {
            return Err(
                "RCS_BOOLEAN_MATRIX_EVALUATION must be selected, serial, or parallel".into(),
            );
        }
    };
    let key = if proving {
        let guard = tracing::subscriber::set_default(setup_phases.clone());
        let mut key = Verifier::from_rcs(prepared.bridge.source(), Profile::default())?;
        key.set_experimental_boolean_matrix_evaluation(matrix_mode)?;
        drop(guard);
        assert_eq!(
            format!("{:?}", key.program_id()),
            BASELINE_ID,
            "frozen program/key changed"
        );
        Some(key)
    } else {
        None
    };
    let key_prepare_ms = start.elapsed().as_secs_f64() * 1000.;
    let mut packed_workloads = BTreeMap::new();
    let mut validation = Vec::new();
    for &copies in &multipliers {
        // The claim is independently typed and the adapter schema is fixed.
        let (statement, frames) = repeat_closed(&base, &prepared.frames, anchor, copies);
        assert!(
            statement
                .counts
                .iter()
                .zip(&frames)
                .all(|(n, rows)| *n as usize == rows.len())
        );
        check_clone_construction(
            &prepared.frames,
            &frames,
            anchor,
            copies,
            base.read_once.len(),
        );
        if copies <= 4 {
            validate::local_frames(prepared.bridge.source(), &frames)?;
        }
        assert!(balanced(prepared.bridge.source(), &statement, &frames)?);
        let mut changed = statement.clone();
        changed.read_once[0][1] ^= 1;
        assert!(!balanced(prepared.bridge.source(), &changed, &frames)?);
        if copies > 1 {
            let mut duplicate = frames.clone();
            for rows in duplicate.iter_mut().skip(anchor + 1) {
                for row in rows {
                    row[0] %= base.read_once.len() as u64;
                }
            }
            assert!(!balanced(prepared.bridge.source(), &statement, &duplicate)?);
        }
        let total_words: usize = frames.iter().flatten().map(Vec::len).sum();
        let ports: usize = prepared
            .bridge
            .source()
            .components
            .iter()
            .zip(&frames)
            .map(|(c, rows)| {
                c.left.iter().chain(&c.right).map(Vec::len).sum::<usize>() * rows.len()
            })
            .sum();
        let item = json!({"copies":copies,"source_visits":445*copies,"adapter_visits":35*copies+1,
            "total_visits":480*copies+1,"public_rows":35*copies,"anchor_visits":1,
            "keccak_permutations":17*copies,"native_keccak_blocks":(17*copies).div_ceil(256),
            "boolean_rows":prepared.validation.boolean_rows*copies,
            "boolean_terms":prepared.validation.boolean_terms*copies,"frame_words":total_words,"port_words":ports,
            "local_equations":true,"full_integer_multiset_balance":true,"changed_public_row_rejected":true,
            "local_equation_validation":if copies<=4 {"all_actual_frames"} else {"base_actual_equations_plus_exact_clone_invariant_and_zero_equation_adapters"},
            "duplicate_public_addresses_rejected":copies>1});
        eprintln!("{}", json!({"stage":"validated","workload":item}));
        validation.push(item);
        if let Some(key) = &key {
            let start = Instant::now();
            let (header, words) = pack_frames(key.program(), &frames, vec![])?;
            let pack_ms = start.elapsed().as_secs_f64() * 1000.;
            packed_workloads.insert(copies, (statement, header, words, pack_ms));
        }
        // Large frame tables and audit temporaries are dropped before the next size.
    }
    std::fs::write(
        out.join("validation.json"),
        serde_json::to_vec_pretty(&validation)?,
    )?;
    if !proving {
        return Ok(());
    }
    let key = key.unwrap();
    if !packed_workloads.contains_key(&1) {
        let start = Instant::now();
        let (header, words) = pack_frames(key.program(), &prepared.frames, vec![])?;
        packed_workloads.insert(
            1,
            (
                base.clone(),
                header,
                words,
                start.elapsed().as_secs_f64() * 1000.,
            ),
        );
    }
    // The cold warm-up always has one copy; measured sizes rotate each round.
    let mut schedule = vec![("warmup".to_owned(), 1)];
    for round in 0..rounds {
        for at in 0..multipliers.len() {
            schedule.push((
                format!("round{}", round + 1),
                multipliers[(at + round) % multipliers.len()],
            ));
        }
    }
    let mut runs = Vec::new();
    for (round, copies) in schedule {
        let (statement, header, words, pack_ms) = &packed_workloads[&copies];
        let owned = words.clone(); // allocation/copy outside the proving timer
        let phases = phase_profile::Profile::default();
        let guard = tracing::subscriber::set_default(phases.clone());
        let resources_before = rusage::read();
        let start = Instant::now();
        let proof = key.prove_owned(statement, header, owned)?;
        let prove_ms = start.elapsed().as_secs_f64() * 1000.;
        let resource_usage = rusage::difference(resources_before, rusage::read());
        drop(guard);
        assert!(phases.report().get("Common before Keccak base").is_some(),
            "profiling requires the instrumented RCS artifact, not a retained baseline library");
        let start = Instant::now();
        assert!(key.verify(statement, header, &proof));
        let verify_ms = start.elapsed().as_secs_f64() * 1000.;
        let mut changed = statement.clone();
        changed.read_once[0][1] ^= 1;
        assert!(!key.verify(&changed, header, &proof));
        std::fs::write(out.join(format!("{round}-{copies}x-proof.bin")), &proof)?;
        if round == "round1" {
            std::fs::write(
                out.join(format!("{copies}x-statement.json")),
                serde_json::to_vec_pretty(statement)?,
            )?;
            std::fs::write(
                out.join(format!("{copies}x-header.json")),
                serde_json::to_vec_pretty(header)?,
            )?;
        }
        let item = json!({"round":round,"copies":copies,"accepted":true,"changed_statement_rejected":true,
            "prove_ms":prove_ms,"verify_ms":verify_ms,"pack_ms":pack_ms,"packed_words":words.len(),
            "tiles":header.tiles.len(),"pcs":pcs_layout(header,&proof),"proof_bytes":proof.len(),
            "max_rss_kib":rss_kib(),"phase_profile":phases.report(),"phase_tree":phases.tree_report(),"rusage":resource_usage});
        eprintln!("{}", json!({"stage":"proved","result":item}));
        runs.push(item);
        std::fs::write(out.join("runs.json"), serde_json::to_vec_pretty(&runs)?)?;
    }
    let report = json!({"scope":"Fixed-key closed PermCS workload repetition; repeated run/allocator origins. This is not a block, transaction batch, or one larger EVM message.",
        "baseline_commit":"1ac228eb49650e33519ccf92cb1e97360b1fcf5e","program_id":format!("{:?}",key.program_id()),
        "source_components":anchor,"all_components":key.program().components.len(),"source_width":prepared.bridge.tuple_width(),
        "input_bits":key.program().input_bits,"output_bits":key.program().output_bits,"tuple_words":key.program().tuple_words,
        "matrix_mode":matrix_mode_name,"matrix_plan":key.experimental_boolean_matrix_plan_statistics(),
        "compile_ms":compile_ms,"key_prepare_ms":key_prepare_ms,"setup_phase_profile":setup_phases.report(),
        "protocol_version":rcs::PROTOCOL_VERSION,"profile":Profile::default(),"log_inv_rate":base.log_inv_rate,
        "backend_threads":parallel::num_threads(),"rayon_num_threads_env":std::env::var("RAYON_NUM_THREADS").ok(),
        "rusage_scope":"RUSAGE_SELF deltas across proving only, all process threads; packed clone and verification excluded. Null on unsupported hosts or syscall failure.",
        "multipliers":multipliers,"measured_rounds":rounds,
        "validation":validation,"runs":runs});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
