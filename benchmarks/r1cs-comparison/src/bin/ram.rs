//! Keccak-free RCS program with a public list, calls, a nonlinear transition and RAM.
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
#[path = "../../../../examples/support/profile.rs"]
mod profile;
use flock_core::pcs::ligerito::{LigeritoProfile, embedded_security_config};
use rcs::{
    Program, Statement, Verifier,
    compiler::{ComponentBuilder, Word},
    flock::Flock,
    verifier::{self, BooleanBackend, Profile, pack_frames},
};
use serde_json::json;
use std::time::Instant;

const ROUNDS: usize = 24;
const CELLS: usize = 1024;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn step(mut x: u64) -> u64 {
    for _ in 0..ROUNDS {
        x = (x & (x.rotate_right(7) ^ x.rotate_right(13))) ^ x.rotate_right(1);
    }
    x
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    let backend = &args[1];
    let n = args[2].parse::<usize>()?;
    let t = args[3].parse::<usize>()?;
    let repeats = args[4].parse::<usize>()?;
    assert!(matches!(backend.as_str(), "rmfe16" | "rs64" | "flock"));
    assert!(matches!(n, 4096 | 65536));
    parallel::set_num_threads(t);
    parallel::init();
    assert_eq!(parallel::num_threads(), t);
    assert_eq!(rayon::current_num_threads(), t);

    let entry = ComponentBuilder::new(0, 0).finish();
    let mut reader = ComponentBuilder::new(1, 0);
    let record: [Word; 4] = std::array::from_fn(|_| reader.allocate_word());
    reader.read_once(record[0], &record[1..]);
    reader.call(2, &record);
    let mut reader = reader.finish();
    reader.component.right.remove(0); // one read-once tuple per invocation
    let mut worker = ComponentBuilder::new(2, 4);
    let read = worker.allocate_word();
    let previous = worker.allocate_bits(32);
    let mut x: Vec<_> = (0..64)
        .map(|i| read.bits().bit(i).xor(Word(2).bits().bit(i)))
        .collect();
    for _ in 0..ROUNDS {
        x = (0..64)
            .map(|i| {
                let other = x[(i + 7) % 64].clone().xor(x[(i + 13) % 64].clone());
                worker
                    .product(x[i].clone(), other)
                    .xor(x[(i + 1) % 64].clone())
            })
            .collect();
    }
    for (i, bit) in x.into_iter().enumerate() {
        worker.assert_zero(bit.xor(Word(3).bits().bit(i as u32)));
    }
    worker.ram_access(
        Word(0).low32(),
        previous,
        Word(1).low32(),
        &[read],
        &[Word(3)],
    );
    let worker = worker.finish();
    let program = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![
            entry.component.clone(),
            reader.component.clone(),
            worker.component.clone(),
        ],
    };
    let boolean = if backend == "rs64" {
        BooleanBackend::Rs64
    } else {
        BooleanBackend::Rmfe16
    };
    let use_flock = backend == "flock";
    let fkey = use_flock.then(|| Flock::new(&program)).transpose()?;
    let tkey = (!use_flock)
        .then(|| {
            Verifier::new(verifier::Program::from_rcs(
                &program,
                Profile {
                    boolean,
                    ..Default::default()
                },
            )?)
        })
        .transpose()?;
    let mut runs = Vec::new();
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        // Independent word-level reference for the public trace and the final RAM.
        let mut memory = vec![0u64; CELLS];
        let mut times = vec![0u32; CELLS];
        let mut history = Vec::with_capacity(n);
        let mut public = Vec::with_capacity(n);
        for i in 0..n {
            let mask = ((run * n + i + 1) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let addr = mask as usize % CELLS;
            history.push((memory[addr], times[addr]));
            memory[addr] = step(memory[addr] ^ mask);
            times[addr] = i as u32 + 1;
            public.push(vec![addr as u64, mask, memory[addr]]);
        }
        assert!(times.iter().all(|v| *v > 0));
        let s = Statement {
            counts: vec![1, n as u32, n as u32],
            public_input: vec![],
            initial_ram: vec![vec![0]; CELLS],
            final_ram: memory.iter().map(|x| vec![*x]).collect(),
            read_once: public,
            log_inv_rate: 1,
        };
        let trace_hash = r1cs_comparison::digest(s.read_once.iter().flatten().copied());
        let output_hash =
            r1cs_comparison::digest(memory.into_iter().chain(times.iter().map(|v| *v as u64)));
        let start = Instant::now();
        let reads: Vec<Vec<u64>> = (0..n)
            .map(|i| [&[i as u64][..], s.read_once[i].as_slice()].concat())
            .collect();
        let rows = parallel::map_collect(n, |i| {
            let mut frame = worker.witness.allocate(&reads[i]);
            frame[read.0 as usize] = history[i].0;
            previous.write(&mut frame, history[i].1 as u64);
            worker.witness.complete(&mut frame);
            frame
        });
        let f = vec![vec![entry.witness.allocate(&[])], reads, rows];
        let witness = ms(start);
        let mut bad = s.clone();
        bad.final_ram[0][0] ^= 1;
        let mut changed = s.clone();
        changed.read_once[n / 2][2] ^= 1;
        let mut r = if let Some(key) = &fkey {
            let start = Instant::now();
            let proof = key.prove(&s, &f, times)?;
            let prove = ms(start);
            let start = Instant::now();
            key.verify(&s, &proof)?;
            let verify = ms(start);
            if run == 0 {
                assert!(key.verify(&changed, &proof).is_err());
                assert!(key.verify(&bad, &proof).is_err());
                let mut tampered = proof.clone();
                tampered.final_times[0] ^= 1;
                assert!(key.verify(&s, &tampered).is_err());
            }
            let pcs = &proof.commitment.params;
            let toml = embedded_security_config(pcs.m, LigeritoProfile::Fast).unwrap();
            assert_eq!(
                toml,
                std::fs::read_to_string(format!("configs/m{}_fast.toml", pcs.m))?
            );
            assert_eq!((pcs.log_inv_rate, pcs.log_batch_size), (1, 6));
            let open = bincode::serialized_size(&proof.proof.pcs_open)? as usize;
            json!({"pcs":pcs,"proof_bytes":proof.size(),"pcs_bytes":open,"other_bytes":proof.size()-open,
                "wiring_bytes":bincode::serialized_size(&proof.proof.wiring)?,
                "committed_bits":pcs.num_lanes.unwrap_or(1<<pcs.log_batch_size)*(1usize<<(pcs.m-pcs.log_batch_size)),
                "prove_ms":prove,"verify_ms":verify,"pack_ms":0.})
        } else {
            let key = tkey.as_ref().unwrap();
            let start = Instant::now();
            let (mut h, w) = pack_frames(key.program(), &f, times)?;
            let pack = ms(start);
            let trace = profile::Profile::default();
            let guard = tracing::subscriber::set_default(trace.clone());
            let start = Instant::now();
            let proof = key.prove(&s, &h, &w)?;
            let prove = ms(start);
            drop(guard);
            let start = Instant::now();
            key.verify(&s, &h, &proof)?;
            let verify = ms(start);
            if run == 0 {
                assert!(key.verify(&changed, &h, &proof).is_err());
                assert!(key.verify(&bad, &h, &proof).is_err());
                h.final_times[0] ^= 1;
                assert!(key.verify(&s, &h, &proof).is_err());
            }
            let stack = usize::from(h.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
            let cfg = leanvm_verifier::derive_config(stack, 1)?;
            let lane = 1usize << (stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
            let mut info = r1cs_comparison::sizes(&proof, stack, &cfg);
            info.as_object_mut().unwrap().extend(json!({
                "profile":trace.report(),"stack":stack,"queries":cfg.queries,"log_inv_rates":cfg.log_inv_rates,
                "folds":cfg.folds,"committed_bits":64*w.len().next_multiple_of(lane),"words":w.len(),
                "prove_ms":prove,"verify_ms":verify,"pack_ms":pack
            }).as_object().unwrap().clone());
            info
        };
        r.as_object_mut().unwrap().extend(
            json!({"run":run,"trace_hash":trace_hash,"output_hash":output_hash,
                "verified":true,"witness_ms":witness,"tampering_checks":if run==0 {3}else{0}
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        runs.push(r);
    }
    println!(
        "{}",
        json!({"backend":backend,"n":n,"threads":t,"cells":CELLS,"rounds":ROUNDS,
        "rows_per_update":worker.component.local_r1cs().unwrap().left.len()+reader.component.local_r1cs().unwrap().left.len(),
        "worker_words":worker.witness.words,"runs":runs})
    );
    Ok(())
}
