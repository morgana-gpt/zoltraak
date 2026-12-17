//! Fixed-key proof benchmark of the existing callable Keccak-f[1600] component.
//! No EVM operations or backend relation are added by this harness.
use rcs::{
    Program, Statement, Verifier,
    description::{Component, FieldAffine, Layer, Relation, WordSource},
    verifier::{Header, Profile, pack_frames},
};
use serde_json::{Value, json};
use std::{
    error::Error,
    path::{Path, PathBuf},
    time::Instant,
};
#[path = "phase_profile.rs"]
mod phase_profile;

type AnyResult<T> = Result<T, Box<dyn Error>>;
const SEED: u64 = 0x6b65_6363_616b_0001;
const BLOCK: usize = 256;
const RC: [u64; 24] = [
    0x0000000000000001,
    0x0000000000008082,
    0x800000000000808a,
    0x8000000080008000,
    0x000000000000808b,
    0x0000000080000001,
    0x8000000080008081,
    0x8000000000008009,
    0x000000000000008a,
    0x0000000000000088,
    0x0000000080008009,
    0x000000008000000a,
    0x000000008000808b,
    0x800000000000008b,
    0x8000000000008089,
    0x8000000000008003,
    0x8000000000008002,
    0x8000000000000080,
    0x000000000000800a,
    0x800000008000000a,
    0x8000000080008081,
    0x8000000000008080,
    0x0000000080000001,
    0x8000000080008008,
];
const ROT: [u32; 25] = [
    0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14,
];

// Scalar x+5*y specification; deliberately separate from the packed prover.
fn reference(mut a: [u64; 25]) -> [u64; 25] {
    for rc in RC {
        let c: [u64; 5] = std::array::from_fn(|x| (0..5).fold(0, |s, y| s ^ a[x + 5 * y]));
        let d: [u64; 5] = std::array::from_fn(|x| c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1));
        for y in 0..5 {
            for x in 0..5 {
                a[x + 5 * y] ^= d[x];
            }
        }
        let mut b = [0; 25];
        for y in 0..5 {
            for x in 0..5 {
                b[y + 5 * ((2 * x + 3 * y) % 5)] = a[x + 5 * y].rotate_left(ROT[x + 5 * y]);
            }
        }
        for y in 0..5 {
            for x in 0..5 {
                a[x + 5 * y] = b[x + 5 * y] ^ (!b[(x + 1) % 5 + 5 * y] & b[(x + 2) % 5 + 5 * y]);
            }
        }
        a[0] ^= rc;
    }
    a
}
fn splitmix(s: &mut u64) -> u64 {
    *s = s.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}
fn fixture(n: usize) -> AnyResult<Vec<Vec<u64>>> {
    if n == 0 || n > u32::MAX as usize {
        return Err("positive u32 count required".into());
    }
    if reference([0; 25])[0] != 0xf1258f7940e1dde7 {
        return Err("zero-state known answer failed".into());
    }
    let mut seed = SEED;
    (0..n)
        .map(|i| {
            let input: [u64; 25] = if i == 0 {
                [0; 25]
            } else {
                std::array::from_fn(|_| splitmix(&mut seed))
            };
            let expected = reference(input);
            let mut donor = input;
            keccak256::keccak_f(&mut donor);
            if donor != expected {
                return Err(format!("independent scalar/reference mismatch at {i}").into());
            }
            Ok(input.into_iter().chain(expected).collect())
        })
        .collect()
}
fn source() -> Program {
    let constant = WordSource::Constant;
    let witness = WordSource::Witness;
    let bridge = (0..50).map(|j| witness(j + 1));
    Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![
            Component {
                subcircuits: vec![],
                witness_words: 1,
                relation: Relation::R1cs {
                    constraints: Layer::default(),
                },
                left: vec![],
                right: vec![vec![constant(0), constant(0)]],
            },
            Component {
                subcircuits: vec![],
                witness_words: 51,
                relation: Relation::FieldR1cs {
                    rows: vec![std::array::from_fn(|_| FieldAffine::default())],
                },
                left: vec![
                    vec![constant(0), constant(2)]
                        .into_iter()
                        .chain(bridge.clone())
                        .collect(),
                ],
                right: vec![
                    vec![constant(2), witness(0)]
                        .into_iter()
                        .chain(bridge)
                        .collect(),
                ],
            },
            rcs::programs::keccak::callable_permutation(2),
        ],
    }
}
fn statement(rows: &[Vec<u64>]) -> AnyResult<Statement> {
    let n: u32 = rows.len().try_into()?;
    if n == 0 || rows.iter().any(|row| row.len() != 50) {
        return Err("claim must contain nonempty 50-word rows".into());
    }
    Ok(Statement {
        counts: vec![1, n, n],
        public_input: vec![],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: rows.to_vec(),
        log_inv_rate: 1,
    })
}
fn frames(rows: &[Vec<u64>]) -> Vec<Vec<Vec<u64>>> {
    vec![
        vec![vec![0]],
        rows.iter()
            .enumerate()
            .map(|(i, row)| {
                std::iter::once(i as u64)
                    .chain(row.iter().copied())
                    .collect()
            })
            .collect(),
        rows.iter()
            .map(|row| row[25..].iter().chain(&row[..25]).copied().collect())
            .collect(),
    ]
}
fn check_local_boundary(src: &Program, rows: &[Vec<u64>], fs: &[Vec<Vec<u64>>]) -> AnyResult<()> {
    use std::collections::BTreeMap;
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    let normalize = |mut v: Vec<u64>| {
        while v.last() == Some(&0) {
            v.pop();
        }
        v
    };
    let mut add = |v: Vec<u64>, sign: i64| {
        *balance.entry(normalize(v)).or_default() += sign;
    };
    add(vec![0, 0], 1);
    for (i, row) in rows.iter().enumerate() {
        add(
            vec![2, i as u64]
                .into_iter()
                .chain(row.iter().copied())
                .collect(),
            1,
        );
    }
    for (c, instances) in src.components.iter().zip(fs) {
        for w in instances {
            for (ports, sign) in [(&c.left, 1), (&c.right, -1)] {
                for p in ports {
                    add(p.iter().map(|x| x.evaluate(w)).collect(), sign);
                }
            }
        }
    }
    if balance.values().any(|&n| n != 0) {
        return Err("exact public/native permutation boundary did not close".into());
    }
    Ok(())
}
fn write_json(path: impl AsRef<Path>, value: &impl serde::Serialize) -> AnyResult<()> {
    std::fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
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
#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}
unsafe extern "C" {
    fn clock_gettime(clock: i32, ts: *mut Timespec) -> i32;
}
fn process_cpu() -> f64 {
    let mut t = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    assert_eq!(unsafe { clock_gettime(2, &mut t) }, 0);
    t.tv_sec as f64 + t.tv_nsec as f64 * 1e-9
}
fn layout(key: &Verifier, header: &Header, live: usize, proof: Option<&[u8]>, n: usize) -> Value {
    let shape = &key.program().shape;
    let stack = (header.word_bits as usize).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane = 1usize << (stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written = live.div_ceil(lane) * lane;
    json!({"profile":shape.profile,"program_id":key.program_id().0,
        "source_components":3,"counts":[1,n,n],"input_bits":shape.input_bits,"output_bits":shape.output_bits,
        "tuple_words":shape.tuple_words,"component_bits":2,"keccak_full_calls":n,
        "paired_cache_calls_per_block":BLOCK,"paired_cache_blocks":n.div_ceil(BLOCK),
        "block_occupancy":n as f64/(n.div_ceil(BLOCK)*BLOCK) as f64,
        "product_skip_available_tasks":n.div_ceil(BLOCK),"cache_bytes":n.div_ceil(BLOCK)*13*1600*8*8,
        "live_words":live,"header_word_bits":header.word_bits,"header_domain_words":1usize<<header.word_bits,
        "tiles":header.tiles.len(),"instance_bits":header.instance_bits,"pcs_stack_log":stack,
        "pcs_domain_words":1usize<<stack,"lane_words":lane,"written_words":written,
        "written_lanes":written/lane,"proof_written_lanes":proof.and_then(|p|p.last().copied()),
        "log_inv_rate":1,"backend_threads":parallel::num_threads(),"rayon_threads":rayon::current_num_threads(),
        "cpu_flags":"linked frozen native rlib; see native-build-manifest.json",
        "backend_source":"fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd"})
}
fn main() -> AnyResult<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        return Err("usage: keccak-baseline prepare N DIR | prove CLAIM.json DIR [REPEAT] | verify CLAIM.json DIR".into());
    }
    let threads: usize = std::env::var("KECCAK_BACKEND_THREADS")
        .unwrap_or_else(|_| "24".into())
        .parse()?;
    parallel::set_num_threads(threads);
    parallel::init();
    let dir = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&dir)?;
    let prep = Instant::now();
    let (rows, fixture_ms) = if args[0] == "prepare" {
        let t = Instant::now();
        let r = fixture(args[1].parse()?)?;
        (r, t.elapsed().as_secs_f64() * 1000.)
    } else {
        (
            serde_json::from_slice::<Vec<Vec<u64>>>(&std::fs::read(&args[1])?)?,
            0.,
        )
    };
    let st = statement(&rows)?;
    let src = source();
    src.validate()?;
    let key_start = Instant::now();
    let key = Verifier::from_rcs(&src, Profile::default())?;
    let key_ms = key_start.elapsed().as_secs_f64() * 1000.;
    if args[0] == "verify" {
        let header: Header = serde_json::from_slice(&std::fs::read(dir.join("header.json"))?)?;
        let proof = std::fs::read(dir.join("proof-0.bin"))?;
        let t = Instant::now();
        let accepted = key.verify(&st, &header, &proof);
        println!(
            "{}",
            json!({"accepted":accepted,"verify_ms":t.elapsed().as_secs_f64()*1000.,"program_id":key.program_id().0,"max_rss_kib":rss_kib()})
        );
        if !accepted {
            return Err("independent public Keccak claim rejected".into());
        }
        return Ok(());
    }
    let fs = frames(&rows);
    check_local_boundary(&src, &rows, &fs)?;
    let packing = Instant::now();
    let (header, packed) = pack_frames(key.program(), &fs, vec![])?;
    let packing_ms = packing.elapsed().as_secs_f64() * 1000.;
    drop(fs);
    write_json(dir.join("source.json"), &src)?;
    write_json(dir.join("backend-key.json"), key.program())?;
    write_json(dir.join("claim.json"), &rows)?;
    write_json(dir.join("statement.json"), &st)?;
    write_json(dir.join("header.json"), &header)?;
    let meta = json!({"fixture_ms":fixture_ms,"key_prepare_ms":key_ms,"packing_ms":packing_ms,
        "prepare_ms":prep.elapsed().as_secs_f64()*1000.,"local_boundary_closed":true,
        "independent_scalar_and_donor_outputs_agree":args[0]=="prepare",
        "fixture_seed":SEED,"fixture_zero_first":true,
        "layout":layout(&key,&header,packed.len(),None,rows.len()),"max_rss_kib":rss_kib()});
    write_json(dir.join("prepare-report.json"), &meta)?;
    if args[0] == "prepare" {
        println!("{meta}");
        return Ok(());
    }
    if args[0] != "prove" {
        return Err("unknown command".into());
    }
    let repeat: usize = args.get(3).map(|x| x.parse()).transpose()?.unwrap_or(1);
    let mut reports = Vec::new();
    let mut previous = None;
    for i in 0..repeat {
        let words = packed.clone();
        let profile = phase_profile::Profile::default();
        let guard = (std::env::var("KECCAK_BASELINE_TRACE").as_deref() == Ok("1"))
            .then(|| tracing::subscriber::set_default(profile.clone()));
        let cpu = process_cpu();
        let t = Instant::now();
        let proof = key.prove_owned(&st, &header, words)?;
        let prove_ms = t.elapsed().as_secs_f64() * 1000.;
        let cpu_ms = (process_cpu() - cpu) * 1000.;
        drop(guard);
        let t = Instant::now();
        let accepted = key.verify(&st, &header, &proof);
        let verify_ms = t.elapsed().as_secs_f64() * 1000.;
        if !accepted {
            return Err("generated native proof rejected".into());
        }
        let mut changed = st.clone();
        changed.read_once[0][25] ^= 1;
        let changed_accepted = key.verify(&changed, &header, &proof);
        if changed_accepted {
            return Err("changed expected output accepted".into());
        }
        let same = previous.as_ref().map(|p: &Vec<u8>| p == &proof);
        std::fs::write(dir.join(format!("proof-{i}.bin")), &proof)?;
        let report = json!({"sample":i,"accepted":accepted,"changed_expected_output_rejected":!changed_accepted,
            "prove_ms":prove_ms,"process_cpu_ms":cpu_ms,"process_cpu_over_wall":cpu_ms/prove_ms,
            "verify_ms":verify_ms,"proof_bytes":proof.len(),"proof_keccak256":keccak256::hash(&proof),
            "same_proof_as_previous":same,"spans":profile.report(),"max_rss_kib":rss_kib(),
            "layout":layout(&key,&header,packed.len(),Some(&proof),rows.len())});
        println!("{report}");
        reports.push(report);
        previous = Some(proof);
    }
    write_json(
        dir.join("proof-report.json"),
        &json!({"preparation":meta,"samples":reports}),
    )?;
    Ok(())
}
