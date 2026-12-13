//! Bare Keccak-f[1600], with the December 9 boolean.rs timing boundaries.
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

#[path = "../../../../examples/support/profile.rs"]
mod profile;

use keccak_comparison::{digest, states};
use leanvm_verifier as whir;
use rcs::{
    Component, Program, Statement, Verifier,
    description::{Layer, Relation, WordSource::*},
    programs::keccak::callable_permutation,
    verifier::{self, BooleanBackend, Header, Profile, pack_frames},
};
use serde_json::json;
use std::time::Instant;

// Keccak has a fixed right port (shape.rs) and the statement supplies a
// single entry (product.rs). Two empty relations balance these mandatory
// ports. The caller views the very same input/output tiles as Keccak.
// There are no auxiliary R1CS rows or independent witness words.
const INPUT: u64 = 1 << 11;
const OUTPUT: u64 = 1 << 12;
fn key() -> rcs::Result<Verifier> {
    let empty = Relation::R1cs {
        constraints: Layer::default(),
    };
    let entry = Component {
        witness_words: 1, // implicit zero, no tile
        relation: empty.clone(),
        left: vec![],
        right: vec![vec![Constant(0), Constant(0)]],
    };
    let lanes = [INPUT, OUTPUT]
        .into_iter()
        .flat_map(|offset| (0..25).map(move |i| Witness((offset / 64) as u32 + i)));
    let caller = Component {
        witness_words: (OUTPUT / 64) as u32 + 25,
        relation: empty,
        left: vec![
            [Constant(0), Constant(2)]
                .into_iter()
                .chain(lanes)
                .collect(),
        ],
        right: vec![],
    };
    let program = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![entry, caller, callable_permutation(2)],
    };
    Verifier::new(verifier::Program::from_rcs(
        &program,
        Profile {
            boolean: BooleanBackend::Rmfe16,
            ..Default::default()
        },
    )?)
}

fn route_calls(header: &mut Header) {
    for i in 0..header.tiles.len() {
        let mut t = header.tiles[i];
        assert_eq!(t.component, 2);
        if t.local.offset >= INPUT {
            t.component = 1;
            header.tiles.push(t);
        }
    }
}

// Count the encoded opening, including pruned paths, from the actual proof.
// See verifier/src/{wire,ring_switch,whir}.rs in the pinned leanVM checkout.
// Each nonzero grind contributes one 16-byte scalar. The original commitment
// root and the stream length prefix stay in the non-opening part.
fn sizes(proof: &rcs::Proof, stack: usize, cfg: &whir::WhirConfig) -> serde_json::Value {
    let total = proof.to_bytes().len();
    let merkle = total - 4 - 16 * proof.stream.len();
    assert_eq!(proof.merkle_openings.len(), cfg.folds.len());
    let nonce = |bits: u32| usize::from(bits != 0);
    let ood = nonce(whir::OOD_GRINDING_BITS) + 1;
    let switch = 64 + nonce(whir::BATCH_GRINDING_BITS);
    let (mut remaining, mut scalars) = (stack, 0usize);
    for (i, &folds) in cfg.folds.iter().enumerate() {
        assert_eq!(proof.merkle_openings[i].len(), cfg.queries[i]);
        remaining -= folds;
        scalars += folds * (4 + nonce(whir::FOLD_GRINDING_BITS));
        scalars += folds + nonce(whir::QUERY_GRINDING_BITS);
        if i + 1 == cfg.folds.len() {
            scalars += (1 << remaining) + 2 * remaining; // residual and tail sumcheck
        } else {
            scalars += 2 + ood; // next root and OOD
        }
    }
    let pcs = merkle + 16 * (scalars + ood + switch);
    json!({
        "proof_bytes": total, "pcs_bytes": pcs, "other_bytes": total - pcs,
        "merkle_bytes": merkle, "whir_stream_bytes": 16 * scalars,
        "initial_ood_bytes": 16 * ood, "ring_switch_bytes": 16 * switch,
        "stream_scalars": proof.stream.len()
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut log_count, mut repeats, mut threads) = (12usize, 7usize, 1usize);
    let mut trace = false;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        match key.as_str() {
            "--log-count" => log_count = args.next().ok_or("log count")?.parse()?,
            "--repeats" => repeats = args.next().ok_or("repeats")?.parse()?,
            "--threads" => threads = args.next().ok_or("threads")?.parse()?,
            "--profile" => trace = true,
            _ => return Err(format!("unknown option {key}").into()),
        }
    }
    parallel::set_num_threads(threads);
    parallel::init();
    assert_eq!(parallel::num_threads(), threads);
    let count = 1usize << log_count;
    let key = key()?;
    let statement = Statement {
        counts: vec![1, count as u32, count as u32],
        public_input: vec![],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    };
    let mut runs = Vec::new();
    let (mut warmup, mut shape) = (json!(null), json!(null));
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        let inputs = states(log_count, run);
        assert_eq!(inputs.len(), count);
        let input_hash = digest(&inputs);
        let start = Instant::now();
        let rows = parallel::map_collect(count, |i| {
            let mut output = inputs[i];
            keccak256::keccak_f(&mut output);
            [output, inputs[i]].concat()
        });
        let frames = [vec![], vec![], rows];
        let witness_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let (mut header, words) = pack_frames(key.program(), &frames, vec![])?;
        route_calls(&mut header);
        let pack_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(words.len(), 75 * count);
        let outputs: Vec<[u64; 25]> = frames[2]
            .iter()
            .zip(&inputs)
            .map(|(r, input)| {
                assert_eq!(&r[25..], input);
                r[..25].try_into().unwrap()
            })
            .collect();
        let output_hash = digest(&outputs);
        drop((frames, inputs, outputs));

        let profile = profile::Profile::default();
        let guard = trace.then(|| tracing::subscriber::set_default(profile.clone()));
        let start = Instant::now();
        let proof = key.prove(&statement, &header, &words)?;
        let prove_ms = start.elapsed().as_secs_f64() * 1000.;
        drop(guard);
        let start = Instant::now();
        key.verify(&statement, &header, &proof)?;
        let verify_ms = start.elapsed().as_secs_f64() * 1000.;
        let stack = usize::from(header.word_bits).max(whir::MIN_STACKED_LOG);
        let cfg = whir::derive_config(stack, 1)?;
        let mut record = sizes(&proof, stack, &cfg);
        record.as_object_mut().unwrap().extend(
            json!({
                "run": run, "input_hash": input_hash, "output_hash": output_hash, "verified": true,
                "witness_ms": witness_ms, "pack_ms": pack_ms, "prove_ms": prove_ms,
                "verify_ms": verify_ms, "profile": profile.report()
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        if run == 0 {
            let lane_words = 1usize << (stack - whir::INITIAL_FOLDING_FACTOR);
            shape = json!({
                "witness_words": words.len(), "stack_log": stack, "whir_queries": cfg.queries,
                "whir_rates": cfg.log_inv_rates, "whir_folds": cfg.folds,
                "committed_words": words.len().next_multiple_of(lane_words),
                "lane_words": lane_words, "tiles": header.tiles, "profile": key.program().profile,
                "security_bits": whir::SECURITY_BITS, "merkle_hash": "Keccak-256",
                "field": "GF(2^64)", "challenge_field": "GF(2^128)",
                "query_grinding_bits": whir::QUERY_GRINDING_BITS,
                "fold_grinding_bits": whir::FOLD_GRINDING_BITS,
                "batch_grinding_bits": whir::BATCH_GRINDING_BITS,
                "ood_grinding_bits": whir::OOD_GRINDING_BITS, "ood_samples": 1
            });
            warmup = record;
        } else {
            runs.push(record);
        }
    }
    println!(
        "{}",
        json!({
            "backend": "rmfe16", "instances": count, "threads": threads, "bare": true,
            "log_inv_rate": 1, "shape": shape, "warmup": warmup, "runs": runs
        })
    );
    Ok(())
}
