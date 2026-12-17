//! Rectangular dense ABC tables for cyclic Boolean AND constraints.
#[cfg(feature = "audit-jemalloc")]
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
use rcs::description::{AffineBit, Layer, Relation, WordSource};
use rcs::verifier::{BooleanBackend, Profile, pack_frames};
use rcs::{Component, Program, Statement, Verifier};
use serde_json::json;
use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    path::PathBuf,
    time::Instant,
};
#[path = "support/profile.rs"]
mod phase_profile;
#[path = "support/rusage.rs"]
mod rusage;

type Frames = Vec<Vec<Vec<u64>>>;
const SEED: u64 = 0x7a6f6c747261616b;
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}
fn source(rows: usize) -> Program {
    let constraints = Layer {
        left: (0..rows).map(|row| AffineBit::wire(row as u32)).collect(),
        right: (0..rows)
            .map(|row| AffineBit::wire(((row + 1) % rows) as u32))
            .collect(),
        add: (0..rows)
            .map(|row| AffineBit::wire((rows + row) as u32))
            .collect(),
    };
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
                right: vec![vec![WordSource::Constant(0), WordSource::Constant(0)]],
            },
            Component {
                subcircuits: vec![],
                witness_words: (2 * rows / 64) as u32,
                relation: Relation::R1cs { constraints },
                left: vec![],
                right: vec![],
            },
        ],
    }
}
fn frames(rows: usize, instances: usize) -> Frames {
    let words = rows / 64;
    let body = parallel::map_collect(instances, |instance| {
        let mut frame = vec![0u64; 2 * words];
        for (word, value) in frame[..words].iter_mut().enumerate() {
            *value = mix(SEED
                ^ (instance as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ (word as u64).wrapping_mul(0xd1b54a32d192ed03));
        }
        for word in 0..words {
            let shifted = (frame[word] >> 1) | (frame[(word + 1) % words] << 63);
            frame[words + word] = frame[word] & shifted;
        }
        frame
    });
    vec![vec![vec![0]], body]
}
fn statement(instances: usize) -> Statement {
    Statement {
        counts: vec![1, instances as u32],
        public_input: vec![],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    }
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
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(2..=5).contains(&args.len()) {
        return Err("ordinary|rmfe16|rs64 OUT [ROWS] [INSTANCES_CSV] [ROUNDS]".into());
    }
    let boolean = match args[0].as_str() {
        "ordinary" => BooleanBackend::Ordinary,
        "rmfe16" => BooleanBackend::Rmfe16,
        "rs64" => BooleanBackend::Rs64,
        _ => return Err("unknown Boolean backend".into()),
    };
    parallel::set_num_threads(24);
    parallel::init();
    let rows: usize = args.get(2).map_or("8192", String::as_str).parse()?;
    let counts: Vec<usize> = args
        .get(3)
        .map_or("18318,36637,73274", String::as_str)
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let rounds: usize = args.get(4).map_or("3", String::as_str).parse()?;
    assert!(rows >= 64 && rows.is_multiple_of(64) && rows <= 65536);
    assert!(!counts.is_empty() && counts.iter().all(|&n| (16..=1 << 20).contains(&n)));
    assert!(counts.iter().copied().max().unwrap() * rows <= 1_200_000_000);
    assert!((1..=10).contains(&rounds));
    let out = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out)?;
    let source = source(rows);
    source.validate()?;
    std::fs::write(out.join("source.json"), serde_json::to_vec(&source)?)?;
    let profile = Profile {
        boolean,
        ..Default::default()
    };
    let started = Instant::now();
    let key = Verifier::from_rcs(&source, profile)?;
    let key_prepare_ms = started.elapsed().as_secs_f64() * 1000.;
    let warmup_count = 256usize;
    let mut packed = BTreeMap::new();
    let mut preparation = vec![];
    for instances in std::iter::once(warmup_count).chain(counts.iter().copied()) {
        if packed.contains_key(&instances) {
            continue;
        }
        let started = Instant::now();
        let witness = frames(rows, instances);
        let generation_ms = started.elapsed().as_secs_f64() * 1000.;
        if instances == warmup_count {
            rcs::programs::evm::validate::local_frames(&source, &witness)?;
        }
        let samples = json!({"first_input":witness[1][0][0],"first_output":witness[1][0][rows/64],
            "last_input":witness[1][instances-1][rows/64-1],"last_output":witness[1][instances-1][2*rows/64-1]});
        let mut checksum = std::collections::hash_map::DefaultHasher::new();
        witness.hash(&mut checksum);
        let witness_checksum = format!("{:016x}", checksum.finish());
        let started = Instant::now();
        let (header, words) = pack_frames(key.program(), &witness, vec![])?;
        let packing_ms = started.elapsed().as_secs_f64() * 1000.;
        preparation.push(json!({"instances":instances,"row_instances":rows*instances,"generation_ms":generation_ms,
            "packing_ms":packing_ms,"packed_words":words.len(),"tiles":header.tiles.len(),
            "header_word_bits":header.word_bits,"header_instance_bits":header.instance_bits,"samples":samples,"witness_checksum_noncryptographic":witness_checksum}));
        packed.insert(instances, (statement(instances), header, words));
    }
    let mut schedule = vec![("warmup".to_string(), warmup_count)];
    for &n in &counts {
        schedule.push(("size-warmup".to_string(), n));
    }
    for round in 0..rounds {
        for position in 0..counts.len() {
            schedule.push((
                format!("round{}", round + 1),
                counts[(position + round) % counts.len()],
            ));
        }
    }
    let mut runs = vec![];
    for (round, instances) in schedule {
        let (statement, header, words) = &packed[&instances];
        let owned = words.clone(); // outside proving timer
        let phases = phase_profile::Profile::default();
        let guard = tracing::subscriber::set_default(phases.clone());
        let resources = rusage::read();
        let started = Instant::now();
        let proof = key.prove_owned(statement, header, owned)?;
        let prove_ms = started.elapsed().as_secs_f64() * 1000.;
        let usage = rusage::difference(resources, rusage::read());
        drop(guard);
        let phase_report = phases.report();
        assert!(
            phase_report.get("Common Boolean messages").is_some(),
            "instrumented core required"
        );
        if boolean == BooleanBackend::Rmfe16 {
            assert!(phase_report.get("Common RMFE projection").is_some());
            assert!(phase_report.get("Common RMFE normalization").is_some());
        } else if boolean == BooleanBackend::Rs64 {
            assert!(phase_report.get("Common RS64 skip").is_some());
            assert!(phase_report.get("Common RS64 normalization").is_some());
        } else if instances != warmup_count {
            assert!(phase_report.get("Packed Boolean capture").is_some());
        }
        let started = Instant::now();
        assert!(key.verify(statement, header, &proof));
        let verify_ms = started.elapsed().as_secs_f64() * 1000.;
        let file = format!("{round}-{instances}");
        std::fs::write(out.join(format!("{file}.proof")), &proof)?;
        if round == "round1" {
            std::fs::write(
                out.join(format!("{instances}-header.json")),
                serde_json::to_vec_pretty(header)?,
            )?;
            std::fs::write(
                out.join(format!("{instances}-statement.json")),
                serde_json::to_vec_pretty(statement)?,
            )?;
        }
        let item = json!({"round":round,"instances":instances,"rows":rows,"row_instances":rows*instances,
            "accepted":true,"prove_ms":prove_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),
            "common_ms":phase_report["Tiled common quadratic layer"][1],"phase_profile":phase_report,
            "phase_tree":phases.tree_report(),"rusage":usage,"max_rss_kib":rss_kib()});
        eprintln!(
            "{}",
            json!({"stage":"proved","round":round,"instances":instances,"prove_ms":prove_ms,"common_ms":item["common_ms"]})
        );
        runs.push(item);
        std::fs::write(out.join("runs.json"), serde_json::to_vec_pretty(&runs)?)?;
    }
    // A real product violation must reject; this small sanity run is not timed.
    let mut invalid = frames(rows, warmup_count);
    invalid[1][0][rows / 64] ^= 1;
    let (header, words) = pack_frames(key.program(), &invalid, vec![])?;
    let proof = key.prove_owned(&statement(warmup_count), &header, words)?;
    assert!(!key.verify(&statement(warmup_count), &header, &proof));
    let (graph, _) = key.program().matrices.description();
    let result = json!({"scope":"Dense evaluated ABC tables, not dense coefficient matrices. Isolated cyclic AND constraints, no EVM/Keccak/resource-manager workload. Complete proofs provide actual verification; common-stage timing isolates the nonlinear reduction with its packing/projection/normalization.",
        "backend":args[0],"allocator":if cfg!(feature="audit-jemalloc"){"jemalloc"}else{"system"},"rows":rows,"counts":counts,"rounds":rounds,"seed":SEED,"profile":profile,
        "protocol_version":rcs::PROTOCOL_VERSION,"program_id":format!("{:?}",key.program_id()),
        "input_bits":key.program().input_bits,"output_bits":key.program().output_bits,"component_count":2,
        "matrix_nodes":graph.node_count(),"key_prepare_ms":key_prepare_ms,"preparation":preparation,
        "backend_threads":parallel::num_threads(),"rayon_threads":rayon::current_num_threads(),
        "invalid_product_rejected":true,"runs":runs});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&result)?)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
