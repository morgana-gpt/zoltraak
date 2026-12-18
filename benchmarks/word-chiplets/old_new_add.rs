//! Matched complete v14 Boolean/Rs64 and word-chiplet addition proofs.
//!
//! Each private row is [a,b,sum] with a+b=sum as nonoverflowing u64 integers.
//! A separate one-word entry receipt binds the same public nonce on both sides.
//! This measures an isolated arithmetic batch, not EVM execution or call trees.
use rcs::{
    Statement, Verifier,
    dsl::{Builder, Program as DslProgram},
    verifier::{BooleanBackend, Profile, pack_frames},
    word_chiplets::{
        matrix::{AffineWord, ComponentMatrix, WordTerm},
        permutation::{
            ComponentPorts, PermutationPlan, PublicTuple, SchemaId, Side, TuplePort, TupleSchema,
        },
        protocol::{ADD_CARRY, WordProgram},
        tiling::{ChipletId, ComponentImages, Invocation},
    },
};
use serde_json::{Value, json};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::Instant,
};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const NONCE: u64 = 0xfedcba9876543210;
const SIDE_IDS: [ChipletId; 2] = [ChipletId(54), ChipletId(55)];

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

fn mix(mut n: u64) -> u64 {
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}

pub(crate) fn witness(count: u32, salt: usize) -> (Frames, String, f64) {
    let started = Instant::now();
    let mut hash = std::hash::DefaultHasher::new();
    let rows = (0..count)
        .map(|index| {
            let seed = (u64::from(index) + 1).wrapping_mul(0x9e3779b97f4a7c15)
                ^ (salt as u64).wrapping_mul(0xd1b54a32d192ed03);
            let a = mix(seed);
            let space = u128::from(u64::MAX) - u128::from(a) + 1;
            let b = (u128::from(mix(seed ^ 0xabcdef0123456789)) % space) as u64;
            let sum = a.checked_add(b).unwrap();
            let row = vec![a, b, sum];
            row.hash(&mut hash);
            row
        })
        .collect();
    NONCE.hash(&mut hash);
    let frames = vec![rows, vec![vec![NONCE]]];
    (frames, format!("{:016x}", hash.finish()), ms(started))
}

/// Shared exact three-word nonoverflowing u64 addition relation.
pub(crate) fn old_add_definition() -> rcs::dsl::Definition {
    let mut worker = Builder::new(3);
    worker.assert_add(worker.input(0), worker.input(1), worker.input(2), 64);
    worker.finish_permutation(&[])
}

pub(crate) fn old_key() -> Outcome<(Verifier, Value)> {
    let started = Instant::now();
    let entry = Builder::new(1);
    let source = DslProgram::compile(
        1,
        vec![old_add_definition(), entry.finish(&[]).word_frame()],
    )?
    .source;
    assert_eq!(source.components[0].witness_words, 3);
    assert_eq!(source.components[1].witness_words, 1);
    let source_ms = ms(started);
    let boolean_rows = source.components[0].local_r1cs().unwrap().left.len();
    assert_eq!(boolean_rows, 65);
    assert!(source.components[0].left.is_empty() && source.components[0].right.is_empty());
    assert!(source.components[1].left.is_empty());
    assert_eq!(source.components[1].right.len(), 1);
    assert_eq!(
        source.components[1].right[0]
            .iter()
            .map(|word| word.evaluate(&[NONCE]))
            .collect::<Vec<_>>(),
        vec![0, 1, NONCE]
    );
    let started = Instant::now();
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Default::default()
    };
    let key = Verifier::from_rcs(&source, profile)?;
    let prepare_ms = ms(started);
    let metadata = json!({
        "source_build_ms": source_ms,
        "prepare_key_ms": prepare_ms,
        "source_primary_words_per_addition": 3,
        "entry_primary_words": 1,
        "boolean_rows": boolean_rows,
        "padded_boolean_rows": boolean_rows.next_power_of_two(),
        "source": source,
        "profile": profile,
        "program_id": format!("{:?}",key.program_id()),
        "prover_api": "pack_frames then prove_owned; returned packed buffer is transferred without an avoidable clone",
    });
    Ok((key, metadata))
}

pub(crate) fn word_key(count: u32) -> Outcome<(WordProgram, Value)> {
    let started = Instant::now();
    let worker = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 3,
            rows: vec![
                AffineWord::column(0),
                AffineWord::column(1),
                AffineWord::column(2),
                AffineWord::default(),
                AffineWord::new(
                    0,
                    (0..3).map(|column| WordTerm {
                        column,
                        coefficient: 1,
                    }),
                ),
            ],
        },
        invocations: vec![Invocation {
            chiplet: ADD_CARRY,
            image_rows: (0..5).collect(),
        }],
    };
    let entry = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 1,
            rows: vec![],
        },
        invocations: vec![],
    };
    let counts = vec![count, 1];
    let ports = vec![
        ComponentPorts {
            witness_words: 3,
            tuples: vec![],
        },
        ComponentPorts {
            witness_words: 1,
            tuples: vec![TuplePort {
                side: Side::Receive,
                schema: SchemaId(0),
                fields: vec![AffineWord::column(0)],
            }],
        },
    ];
    // Schema ID 0 and exact arity 1 encode [0,1,nonce], identical to old entry 1.
    let boundary = [
        vec![PublicTuple {
            schema: SchemaId(0),
            fields: vec![NONCE],
        }],
        vec![],
    ];
    let plan = PermutationPlan::new(
        vec![TupleSchema {
            id: SchemaId(0),
            words: 1,
        }],
        ports,
        counts.clone(),
        boundary,
        SIDE_IDS,
    )?;
    let context = format!("{:?}", plan.context_digest());
    let live = plan.live_counts();
    let source_ms = ms(started);
    let components = vec![worker, entry];
    let source = serde_json::to_value(&components)?;
    let started = Instant::now();
    let key = WordProgram::new_with_permutation(components, counts, plan)?;
    let prepare_ms = ms(started);
    assert_eq!(key.committed_words(), 3 * count as usize + 1);
    let metadata = json!({
        "source_build_ms": source_ms,
        "prepare_key_ms": prepare_ms,
        "source_primary_words_per_addition": 3,
        "entry_primary_words": 1,
        "nonlinear_carry_products": 64,
        "linear_initial_residual_bits": 1,
        "addition_image_ports": 5,
        "bus_live_counts": live,
        "bus_context": context,
        "source_arithmetic_components": source,
        "prover_api": "WordProgram::prove, including primary packing, commitment, permutation and closing WHIR",
    });
    Ok((key, metadata))
}

pub(crate) fn statement(count: u32) -> Statement {
    Statement {
        counts: vec![count, 1],
        public_input: vec![NONCE],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    }
}

fn prove_old(
    key: &Verifier,
    count: u32,
    frames: &Frames,
    round: usize,
    checksum: &str,
    generation_ms: f64,
    out: &Path,
) -> Outcome<Value> {
    let public = statement(count);
    let outer = Instant::now();
    let stage = Instant::now();
    let (header, words) = pack_frames(key.program(), frames, vec![])?;
    let pack_ms = ms(stage);
    let packed_words = words.len();
    assert_eq!(packed_words, 3 * count as usize + 1);
    let stage = Instant::now();
    let proof = key.prove_owned(&public, &header, words)?;
    let prove_ms = ms(stage);
    let outer_ms = ms(outer);
    let stage = Instant::now();
    assert!(
        key.verify(&public, &header, &proof),
        "old complete proof rejected"
    );
    let verify_ms = ms(stage);
    if round == 1 {
        std::fs::write(out.join(format!("old_n{count}.proof")), &proof)?;
    }
    Ok(
        json!({"backend":"v14_boolean_rs64","count":count,"round":round,"warmup":round==0,
        "salt":round,"logical_input_checksum_noncryptographic":checksum,"witness_generation_ms":generation_ms,
        "primary_words":packed_words,"outer_prove_ms":outer_ms,"packing_ms":pack_ms,"prove_after_packing_ms":prove_ms,
        "verify_ms":verify_ms,"proof_bytes":proof.len(),"accepted":true,"header":header}),
    )
}

fn prove_word(
    key: &WordProgram,
    count: u32,
    frames: &Frames,
    round: usize,
    checksum: &str,
    generation_ms: f64,
    out: &Path,
) -> Outcome<Value> {
    let started = Instant::now();
    let proof = key.prove(frames)?;
    let outer_ms = ms(started);
    let started = Instant::now();
    assert!(key.verify(&proof), "new complete proof rejected");
    let verify_ms = ms(started);
    if round == 1 {
        std::fs::write(out.join(format!("word_n{count}.proof")), &proof)?;
    }
    Ok(
        json!({"backend":"word_add_with_permutation","count":count,"round":round,"warmup":round==0,
        "salt":round,"logical_input_checksum_noncryptographic":checksum,"witness_generation_ms":generation_ms,
        "primary_words":3*count+1,"outer_prove_ms":outer_ms,"verify_ms":verify_ms,
        "proof_bytes":proof.len(),"accepted":true}),
    )
}

fn negatives(old: &Verifier, word: &WordProgram, count: u32, frames: &Frames) -> Outcome<Value> {
    let mut outcomes = vec![];
    for (label, component, column) in [("wrong_sum", 0, 2), ("wrong_entry_nonce", 1, 0)] {
        let mut malformed = frames.clone();
        malformed[component][0][column] ^= 1;
        let (header, packed) = pack_frames(old.program(), &malformed, vec![])?;
        let proof = old.prove_owned(&statement(count), &header, packed)?;
        assert!(
            !old.verify(&statement(count), &header, &proof),
            "old accepted {label}"
        );
        let proof = word.prove(&malformed)?;
        assert!(!word.verify(&proof), "word accepted {label}");
        outcomes.push(json!({"control":label,"old_rejected":true,"word_rejected":true}));
    }
    Ok(json!({"count":count,"controls":outcomes}))
}

fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err("OUT COUNTS_CSV [ROUNDS=3] [WORKERS=4]".into());
    }
    let out = PathBuf::from(&args[0]);
    std::fs::create_dir_all(&out)?;
    let counts: Vec<u32> = args[1]
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let rounds: usize = args.get(2).map_or("3", String::as_str).parse()?;
    let workers: usize = args.get(3).map_or("4", String::as_str).parse()?;
    assert!(rounds > 0 && workers > 0 && counts.iter().all(|&n| n > 0 && n <= 65536));
    parallel::set_num_threads(workers);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), workers);
    let mut keys = vec![];
    let mut runs = vec![];
    let mut rejected = vec![];
    let mut commitment_shapes = vec![];
    for count in counts {
        let words = 3 * count as usize + 1;
        let logical_log = words.next_power_of_two().ilog2() as usize;
        let stack_log = logical_log.max(leanvm_verifier::MIN_STACKED_LOG);
        let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
        commitment_shapes.push(json!({"count":count,"logical_primary_words":words,
            "logical_word_log":logical_log,"stack_log":stack_log,"lane_words":lane_words,
            "committed_lanes":words.div_ceil(lane_words),
            "committed_capacity_words":words.div_ceil(lane_words)*lane_words}));
        let (old, old_meta) = old_key()?;
        let (word, word_meta) = word_key(count)?;
        keys.push(json!({"count":count,"old":old_meta,"word":word_meta}));
        for round in 0..=rounds {
            let (frames, checksum, generation_ms) = witness(count, round);
            for backend in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let result = if backend == 0 {
                    prove_old(&old, count, &frames, round, &checksum, generation_ms, &out)?
                } else {
                    prove_word(&word, count, &frames, round, &checksum, generation_ms, &out)?
                };
                eprintln!(
                    "{}",
                    json!({"backend":result["backend"],"count":count,"round":round,
                    "outer_prove_ms":result["outer_prove_ms"],"verify_ms":result["verify_ms"]})
                );
                runs.push(result);
                std::fs::write(out.join("runs.json"), serde_json::to_vec_pretty(&runs)?)?;
            }
        }
        let (frames, _, _) = witness(count, rounds + 1);
        rejected.push(negatives(&old, &word, count, &frames)?);
    }
    let report = json!({"scope":"matched complete isolated nonoverflowing u64 addition and identical public nonce receipt; not EVM",
        "allocator":"system","workers":parallel::num_threads(),"rayon_threads":rayon::current_num_threads(),
        "rounds":rounds,"log_inv_rate":1,"public_nonce":NONCE,"entry_tuple":[0,1,NONCE],
        "security_and_commitment":{"word_field_bits":64,"challenge_field_bits":128,"log_inv_rate":1,
            "min_stacked_log":leanvm_verifier::MIN_STACKED_LOG,
            "initial_folding_factor":leanvm_verifier::INITIAL_FOLDING_FACTOR,
            "ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,
            "batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS,
            "per_count_shared_shapes":commitment_shapes},
        "primary_words":"3N+1: N addition rows and one separate entry receipt word",
        "key_preparation":keys,"runs":runs,"negative_controls":rejected});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"finished":true,"runs":runs.len(),"count_cases":keys.len()})
    );
    Ok(())
}
