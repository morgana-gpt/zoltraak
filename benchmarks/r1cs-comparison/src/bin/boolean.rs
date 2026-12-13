//! A proof that is almost all Boolean rows: many instances of one mixing
//! circuit, each bound to a public read-once cell. Times the Boolean profiles.

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

#[path = "../../../../examples/support/profile.rs"]
mod profile;

use rcs::compiler::{CompiledComponent, ComponentBuilder};
use rcs::verifier::{BooleanBackend, Profile, pack_frames};
use rcs::{Program, Statement, Verifier};
use serde_json::json;
use std::time::Instant;

/// `rounds` rounds of 64 AND gates on one 64-bit word.
/// A `bare` mixer has no tuple at all: nothing binds its instances.
fn mixer(
    rounds: usize,
    bare: bool,
) -> (CompiledComponent, rcs::compiler::Word, rcs::compiler::Word) {
    let mut b = ComponentBuilder::new(1, 0);
    let address = b.allocate_word();
    let value = b.allocate_word();
    if !bare {
        b.read_once(address, &[value]);
    }
    let mut x: Vec<_> = (0..64).map(|i| value.bits().bit(i)).collect();
    for _ in 0..rounds {
        x = (0..64)
            .map(|i| {
                let other = x[(i + 7) % 64].clone().xor(x[(i + 13) % 64].clone());
                b.product(x[i].clone(), other).xor(x[(i + 1) % 64].clone())
            })
            .collect();
    }
    let mut compiled = b.finish();
    // Instances are matched by their read-once cell alone.
    compiled.component.right.remove(0);
    (compiled, address, value)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut log_count, mut rounds, mut repeats, mut threads) = (14usize, 32usize, 3usize, 1usize);
    let mut backend = String::from("rmfe16");
    let (mut trace, mut bare) = (false, false);
    let mut log_inv_rate = 1u32;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        match key.as_str() {
            "--log-count" => log_count = args.next().ok_or("log count")?.parse()?,
            "--rounds" => rounds = args.next().ok_or("rounds")?.parse()?,
            "--repeats" => repeats = args.next().ok_or("repeats")?.parse()?,
            "--threads" => threads = args.next().ok_or("threads")?.parse()?,
            "--backend" => backend = args.next().ok_or("backend")?,
            "--profile" => trace = true,
            "--bare" => bare = true,
            "--log-inv-rate" => log_inv_rate = args.next().ok_or("rate")?.parse()?,
            _ => return Err(format!("unknown option {key}").into()),
        }
    }
    parallel::set_num_threads(threads);
    parallel::init();
    if backend == "flock" && std::env::var_os("RAYON_NUM_THREADS").is_none() {
        unsafe { std::env::set_var("RAYON_NUM_THREADS", threads.to_string()) };
    }
    let boolean = match backend.as_str() {
        "flock" => BooleanBackend::Ordinary,
        "ordinary" => BooleanBackend::Ordinary,
        "rmfe16" => BooleanBackend::Rmfe16,
        "rs64" => BooleanBackend::Rs64,
        _ => return Err(format!("unknown backend {backend}").into()),
    };
    let count = 1usize << log_count;
    let entry = ComponentBuilder::new(0, 0).finish();
    let (worker, address, value) = mixer(rounds, bare);
    let program = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![entry.component.clone(), worker.component.clone()],
    };
    let key = Verifier::new(rcs::verifier::Program::from_rcs(
        &program,
        Profile {
            boolean,
            ..Default::default()
        },
    )?)?;
    // Every run proves a different input, so no run repeats another's proof of work.
    let cell = |run: usize, i: usize| {
        ((i + 1 + run * count) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
    };
    let statement = |run: usize| Statement {
        counts: vec![1, count as u32],
        public_input: vec![],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: (0..if bare { 0 } else { count })
            .map(|i| vec![cell(run, i)])
            .collect(),
        log_inv_rate: log_inv_rate as _,
    };
    let frames = |run: usize| {
        let mut root = entry.witness.allocate(&[]);
        entry.witness.complete(&mut root);
        vec![
            vec![root],
            (0..count)
                .map(|i| {
                    let mut words = worker.witness.allocate(&[]);
                    words[address.0 as usize] = i as u64;
                    words[value.0 as usize] = cell(run, i);
                    worker.witness.complete(&mut words);
                    words
                })
                .collect::<Vec<_>>(),
        ]
    };
    // One warm-up, then every run is timed, with its own span totals.
    let mut runs = Vec::new();
    let mut shape = json!({});
    let mut warmup = json!(null);
    assert!(bare && rounds==32 && log_inv_rate==1);
    assert_eq!(parallel::num_threads(), threads);
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        let statement = statement(run);
        let start = Instant::now();
        let frames = frames(run);
        let witness_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let (header, words) = pack_frames(key.program(), &frames, vec![])?;
        let pack_ms = start.elapsed().as_secs_f64() * 1000.;
        let input_hash = r1cs_comparison::digest(frames[1].iter().map(|w| w[value.0 as usize]));
        drop(frames);
        let profile = profile::Profile::default();
        let guard = trace.then(|| tracing::subscriber::set_default(profile.clone()));
        let start = Instant::now();
        let proof = key.prove(&statement, &header, &words)?;
        let prove_ms = start.elapsed().as_secs_f64() * 1000.;
        drop(guard);
        let start = Instant::now();
        key.verify(&statement, &header, &proof)?;
        let verify_ms = start.elapsed().as_secs_f64() * 1000.;

        let stack = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
        let whir = leanvm_verifier::derive_config(stack, 1)?;
        let mut record = r1cs_comparison::sizes(&proof,stack,&whir);
        record.as_object_mut().unwrap().extend(json!({
            "run":run, "input_hash":input_hash, "verified":true, "witness_ms":witness_ms,
            "pack_ms":pack_ms,"prove_ms":prove_ms,"verify_ms":verify_ms,"profile":profile.report()
        }).as_object().unwrap().clone());
        if run == 0 {
            let lane = 1usize << (stack-leanvm_verifier::INITIAL_FOLDING_FACTOR);
            shape = json!({"witness_words":words.len(), "stack_log":stack,
                "committed_words":words.len().next_multiple_of(lane), "whir_queries":whir.queries,
                "whir_rates":whir.log_inv_rates, "whir_folds":whir.folds});
            warmup = record;
        } else { runs.push(record); }
    }
    println!("{}",json!({"backend":backend,"instances":count,"and_gates":64*rounds,
        "threads":threads,"bare":bare,"log_inv_rate":log_inv_rate,"shape":shape,"warmup":warmup,"runs":runs}));
    Ok(())
}
