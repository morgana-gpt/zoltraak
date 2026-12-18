//! Complete WordProgram comparison of Boolean shifts and mask-based shifts.
//! Every measured proof is verified; fixture generation and verification are
//! outside the proving timer. The outer timer includes return-time buffer drops.
#[cfg(feature = "audit-jemalloc")]
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

use rcs::K;
use rcs::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    protocol::{
        BIT_AND, FIELD_MUL, MASK_LEFT_RETAINED, MASK_LOW_PREFIX, SHIFT_LEFT, SHIFT_RIGHT,
        WordProgram,
    },
    tiling::{ComponentImages, Invocation},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::Instant,
};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const SEED: u64 = 0x776f72645f736866;

#[derive(Clone, Copy, Debug)]
enum Direction {
    Left,
    Right,
}
impl Direction {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
    fn shift(self, amount: u64, input: u64) -> u64 {
        match self {
            Self::Left => input << amount,
            Self::Right => input >> amount,
        }
    }
    fn mask(self, amount: u64) -> u64 {
        match self {
            Self::Left => u64::MAX >> amount,
            Self::Right => ((1u128 << amount) - 1) as u64,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Method {
    Boolean,
    Hybrid,
}
impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Hybrid => "mask_hybrid",
        }
    }
}

struct Config {
    out: PathBuf,
    counts: Vec<usize>,
    workers: usize,
    repeats: usize,
    warmups: usize,
}
fn config() -> Outcome<Config> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("OUT [--counts CSV] [--workers N] [--repeats N] [--warmups N]")?,
    );
    let (mut counts, mut workers, mut repeats, mut warmups) =
        (vec![1, 3, 63, 64, 65, 4096, 65536], 4usize, 5usize, 1usize);
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("missing option value")?;
        match arg.as_str() {
            "--counts" => counts = value.split(',').map(str::parse).collect::<Result<_, _>>()?,
            "--workers" => workers = value.parse()?,
            "--repeats" => repeats = value.parse()?,
            "--warmups" => warmups = value.parse()?,
            _ => return Err(format!("unknown option {arg}").into()),
        }
    }
    if counts.is_empty()
        || counts.iter().any(|&n| n == 0 || n > 1 << 20)
        || counts.iter().copied().collect::<BTreeSet<_>>().len() != counts.len()
        || !(1..=48).contains(&workers)
        || !(1..=15).contains(&repeats)
        || warmups > 5
    {
        return Err("unsupported count, duplicate count, or worker/repeat/warm-up setting".into());
    }
    if out.join("report.json").exists() || out.join("samples.json").exists() {
        return Err("use a fresh output directory".into());
    }
    Ok(Config {
        out,
        counts,
        workers,
        repeats,
        warmups,
    })
}

fn scaled(column: u32, coefficient: u64) -> AffineWord {
    AffineWord::new(
        0,
        [WordTerm {
            column,
            coefficient,
        }],
    )
}
fn component(direction: Direction, method: Method) -> ComponentImages {
    match method {
        Method::Boolean => ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 3,
                rows: (0..3).map(AffineWord::column).collect(),
            },
            invocations: vec![Invocation {
                chiplet: match direction {
                    Direction::Left => SHIFT_LEFT,
                    Direction::Right => SHIFT_RIGHT,
                },
                image_rows: vec![0, 1, 2],
            }],
        },
        Method::Hybrid => {
            let (and_mask, field_result, mask_family) = match direction {
                Direction::Left => (AffineWord::column(3), scaled(4, 0x1b), MASK_LEFT_RETAINED),
                Direction::Right => (
                    AffineWord::new(
                        u64::MAX,
                        [WordTerm {
                            column: 3,
                            coefficient: 1,
                        }],
                    ),
                    AffineWord::column(4),
                    MASK_LOW_PREFIX,
                ),
            };
            ComponentImages {
                // [amount,input,result,mask,and_result]; there is no power word.
                matrix: ComponentMatrix {
                    witness_words: 5,
                    rows: vec![
                        AffineWord::column(0),
                        AffineWord::column(3),
                        AffineWord::column(1),
                        and_mask,
                        AffineWord::column(4),
                        AffineWord::new(
                            1,
                            [WordTerm {
                                column: 3,
                                coefficient: 3,
                            }],
                        ),
                        AffineWord::column(2),
                        field_result,
                    ],
                },
                invocations: vec![
                    Invocation {
                        chiplet: mask_family,
                        image_rows: vec![0, 1],
                    },
                    Invocation {
                        chiplet: BIT_AND,
                        image_rows: vec![2, 3, 4],
                    },
                    Invocation {
                        chiplet: FIELD_MUL,
                        image_rows: vec![5, 6, 7],
                    },
                ],
            }
        }
    }
}

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn semantic(count: usize, round: usize, direction: Direction) -> Vec<[u64; 3]> {
    (0..count)
        .map(|i| {
            // Every complete block covers all amounts, with 0 and 63 first.
            let amount = match i & 63 {
                0 => 0,
                1 => 63,
                k => k as u64 - 1,
            };
            let input = mix(SEED
                ^ (count as u64).wrapping_mul(0xd1b54a32d192ed03)
                ^ (round as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ i as u64);
            [amount, input, direction.shift(amount, input)]
        })
        .collect()
}
fn frames(data: &[[u64; 3]], direction: Direction, method: Method) -> Vec<Vec<Vec<u64>>> {
    vec![
        data.iter()
            .map(|&[amount, input, result]| match method {
                Method::Boolean => vec![amount, input, result],
                Method::Hybrid => {
                    let mask = direction.mask(amount);
                    let conjunction = match direction {
                        Direction::Left => input & mask,
                        Direction::Right => input & !mask,
                    };
                    vec![amount, input, result, mask, conjunction]
                }
            })
            .collect(),
    ]
}
fn checksum<T: Hash>(value: &T) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn save(path: &Path, value: &Value) -> Outcome<()> {
    std::fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

struct Case {
    count: usize,
    direction: Direction,
    components: [ComponentImages; 2],
    programs: [WordProgram; 2],
    prepare_ms: [f64; 2],
}
impl Case {
    fn new(count: usize, direction: Direction) -> Outcome<Self> {
        let components = [
            component(direction, Method::Boolean),
            component(direction, Method::Hybrid),
        ];
        let started = Instant::now();
        let boolean = WordProgram::new(vec![components[0].clone()], vec![count as u32])?;
        let first = started.elapsed().as_secs_f64() * 1000.;
        let started = Instant::now();
        let hybrid = WordProgram::new(vec![components[1].clone()], vec![count as u32])?;
        let second = started.elapsed().as_secs_f64() * 1000.;
        Ok(Self {
            count,
            direction,
            components,
            programs: [boolean, hybrid],
            prepare_ms: [first, second],
        })
    }
}

fn commitment_shape(words: usize) -> Value {
    let stack_log =
        (words.next_power_of_two().ilog2() as usize).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written = words.div_ceil(lane) * lane;
    json!({"stack_log":stack_log,"derived_written_words":written,"derived_written_bytes":8*written,
        "derived_domain_words":1usize<<stack_log,"formula":"WordProverSession::new lane padding; full domain has an implicit zero suffix"})
}

fn sample(
    case: &Case,
    method: Method,
    phase: &str,
    round: usize,
    out: &Path,
    data: &[[u64; 3]],
    generation_ms: f64,
) -> Outcome<Value> {
    let index = match method {
        Method::Boolean => 0,
        Method::Hybrid => 1,
    };
    let program = &case.programs[index];
    let started = Instant::now();
    let frames = frames(data, case.direction, method);
    let frame_generation_ms = started.elapsed().as_secs_f64() * 1000.;
    let semantic_checksum = checksum(&data);
    let frame_checksum = checksum(&frames);
    let started = Instant::now();
    let (proof, profile) = program.prove_profiled(&frames)?;
    let prove_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let verified = program.verify(&proof);
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    if !verified {
        return Err(format!(
            "complete proof rejected: {} {} count {}",
            case.direction.name(),
            method.name(),
            case.count
        )
        .into());
    }
    assert_eq!(profile.primary_words, program.committed_words());
    assert_eq!(
        profile.primary_words,
        case.count * if index == 0 { 3 } else { 5 }
    );
    assert_eq!(
        profile.live_image_words,
        case.count * if index == 0 { 3 } else { 8 }
    );
    let family_ms: f64 = profile.families.iter().map(|f| f.prove_ms).sum();
    let accounted = profile.layout_compile_ms
        + profile.pack_ms
        + profile.matrix_and_secondary_tiling_ms
        + profile.commitment_and_ood_ms
        + family_ms
        + profile.batching_and_transpose_ms
        + profile.sumcheck_and_pcs_opening_ms;
    if accounted > profile.total_ms + 0.01 || profile.total_ms > prove_ms + 0.01 {
        return Err("overlapping or inconsistent stage accounting".into());
    }
    let stem = format!(
        "{phase}-{}-{}-{}-{round}",
        case.direction.name(),
        method.name(),
        case.count
    );
    let proof_path = out.join("proofs").join(format!("{stem}.proof"));
    std::fs::write(&proof_path, &proof)?;
    let result = json!({"phase":phase,"round":round,"direction":case.direction.name(),"method":method.name(),"count":case.count,
        "semantic_checksum_noncryptographic":semantic_checksum,"frame_checksum_noncryptographic":frame_checksum,
        "semantic_generation_ms":generation_ms,"frame_generation_ms":frame_generation_ms,"program_prepare_ms":case.prepare_ms[index],
        "prove_ms":prove_ms,"verify_ms":verify_ms,"accepted":true,"proof_bytes":proof.len(),"proof_file":proof_path,
        "primary_bytes":8*profile.primary_words,"live_image_bytes":8*profile.live_image_words,"padded_image_bytes":8*profile.padded_image_words,
        "semantic_bytes":24*case.count,"commitment_shape":commitment_shape(profile.primary_words),
        "family_total_ms":family_ms,"accounted_stage_ms":accounted,
        "profile_unaccounted_ms":(profile.total_ms-accounted).max(0.),"return_and_drop_tail_ms":(prove_ms-profile.total_ms).max(0.),
        "other_ms":(prove_ms-accounted).max(0.),"profile":profile});
    eprintln!(
        "{}",
        json!({"phase":phase,"direction":case.direction.name(),"method":method.name(),"count":case.count,"round":round,"prove_ms":prove_ms})
    );
    Ok(result)
}

fn controls(out: &Path) -> Outcome<Value> {
    let mut positives = 0;
    let mut negatives = Vec::new();
    for direction in [Direction::Left, Direction::Right] {
        for amount in [0u64, 63] {
            for method in [Method::Boolean, Method::Hybrid] {
                let component = component(direction, method);
                let program = WordProgram::new(vec![component.clone()], vec![1])?;
                let input = 0xfedcba9876543211;
                let data = [[amount, input, direction.shift(amount, input)]];
                let good = frames(&data, direction, method);
                let images = component.matrix.apply(&good[0][0])?;
                if matches!(method, Method::Hybrid) {
                    assert_eq!(images[2] & images[3], images[4]);
                    assert_eq!(K(images[5]) * K(images[6]), K(images[7]));
                    let expected = match direction {
                        Direction::Left if amount == 0 => K(0x1b),
                        Direction::Left => K(1u64 << (64 - amount)),
                        Direction::Right => K(1u64 << amount),
                    };
                    assert_eq!(K(images[5]), expected);
                }
                let proof = program.prove(&good)?;
                assert!(program.verify(&proof));
                positives += 1;
                let mut trailing = proof;
                trailing.push(0);
                assert!(!program.verify(&trailing));
                negatives.push(json!({"direction":direction.name(),"method":method.name(),"amount":amount,"kind":"trailing_data","verifier_rejected":true}));
                let mut wrong = good.clone();
                wrong[0][0][2] ^= 1;
                match program.prove(&wrong) {
                    Ok(proof) => {
                        assert!(!program.verify(&proof));
                        negatives.push(json!({"direction":direction.name(),"method":method.name(),"amount":amount,"kind":"wrong_result","verifier_rejected":true}));
                    }
                    Err(error) => {
                        negatives.push(json!({"direction":direction.name(),"method":method.name(),"amount":amount,"kind":"wrong_result","prover_rejected":error.to_string()}));
                    }
                }
                // Preserve the valid amount-zero masks/results while changing only
                // the raw amount to 64: rejection must not rely on the host shift.
                let mut wrong = frames(&[[0, input, input]], direction, method);
                wrong[0][0][0] = 64;
                match program.prove(&wrong) {
                    Ok(proof) => {
                        assert!(!program.verify(&proof));
                        negatives.push(json!({"direction":direction.name(),"method":method.name(),"kind":"amount_range","verifier_rejected":true}));
                    }
                    Err(error) => {
                        negatives.push(json!({"direction":direction.name(),"method":method.name(),"kind":"amount_range","prover_rejected":error.to_string()}));
                    }
                }
            }
        }
    }
    let report = json!({"phase":"untimed_controls","valid_complete_proofs":positives,"negative_controls":negatives});
    save(&out.join("controls.json"), &report)?;
    Ok(report)
}

fn main() -> Outcome<()> {
    let cfg = config()?;
    std::fs::create_dir_all(cfg.out.join("proofs"))?;
    if let Ok(value) = std::env::var("RAYON_NUM_THREADS") {
        if value.parse::<usize>()? != cfg.workers {
            return Err("RAYON_NUM_THREADS must equal --workers".into());
        }
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(cfg.workers)
        .build_global()?;
    parallel::set_num_threads(cfg.workers);
    parallel::init();
    assert_eq!(parallel::num_threads(), cfg.workers);
    assert_eq!(rayon::current_num_threads(), cfg.workers);
    let controls = controls(&cfg.out)?;
    let mut cases = Vec::new();
    for direction in [Direction::Left, Direction::Right] {
        for &count in &cfg.counts {
            let case = Case::new(count, direction)?;
            for (index, method) in [Method::Boolean, Method::Hybrid].into_iter().enumerate() {
                save(
                    &cfg.out.join(format!(
                        "source-{}-{}-{count}.json",
                        direction.name(),
                        method.name()
                    )),
                    &serde_json::to_value(&case.components[index])?,
                )?;
            }
            cases.push(case);
        }
    }
    let mut samples = Vec::new();
    for warm in 0..cfg.warmups {
        for (ci, case) in cases.iter().enumerate() {
            let started = Instant::now();
            let data = semantic(case.count, warm, case.direction);
            let gen_ms = started.elapsed().as_secs_f64() * 1000.;
            let order = if (ci + warm) % 2 == 0 {
                [Method::Boolean, Method::Hybrid]
            } else {
                [Method::Hybrid, Method::Boolean]
            };
            for method in order {
                samples.push(sample(
                    case, method, "warmup", warm, &cfg.out, &data, gen_ms,
                )?);
                save(&cfg.out.join("samples.json"), &json!(samples))?;
            }
        }
    }
    for round in 1..=cfg.repeats {
        for position in 0..cases.len() {
            let ci = (position + round - 1) % cases.len();
            let case = &cases[ci];
            let started = Instant::now();
            let data = semantic(case.count, cfg.warmups + round, case.direction);
            let gen_ms = started.elapsed().as_secs_f64() * 1000.;
            let order = if (ci + round) % 2 == 0 {
                [Method::Boolean, Method::Hybrid]
            } else {
                [Method::Hybrid, Method::Boolean]
            };
            for method in order {
                samples.push(sample(
                    case, method, "measured", round, &cfg.out, &data, gen_ms,
                )?);
                save(&cfg.out.join("samples.json"), &json!(samples))?;
            }
        }
    }
    let report = json!({"scope":"complete WordProgram proving including packing, both tilings, K-linear matrix, chiplet IOPs, commitment, transcript, matrix adjoint, word sumcheck, PCS opening and return/drop tail; fixture generation, key preparation and verification are separate",
        "allocator":if cfg!(feature="audit-jemalloc"){"configured_jemalloc"}else{"system"},"backend_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "rayon_env":std::env::var("RAYON_NUM_THREADS").ok(),"counts":cfg.counts,"repeats":cfg.repeats,"warmups_per_case_and_method":cfg.warmups,"seed":SEED,
        "order":"paired methods alternate; case order rotates between measured rounds; each measured round uses fresh deterministic inputs",
        "benchmark_driver_commit":option_env!("BENCHMARK_DRIVER_COMMIT"),"runtime_library_commit":option_env!("BENCHMARK_LIBRARY_COMMIT"),
        "arguments":std::env::args().collect::<Vec<_>>(),"controls":controls,"samples":samples});
    save(&cfg.out.join("report.json"), &report)?;
    println!(
        "{}",
        json!({"completed":true,"report":cfg.out.join("report.json")})
    );
    Ok(())
}
