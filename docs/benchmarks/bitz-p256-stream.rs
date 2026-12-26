//! Local benchmark driver for the BitZ PoC. Supply the public P256_INPUTS
//! file from Zoltraak's signature_cost fixtures command, a worker budget
//! and the number of concurrent proofs for each run.
use bitz::{piop::spartan::ecdsa_sha256::*, transcript::Blake3Transcript};
use sha2::{Digest, Sha256};
use std::{
    thread,
    time::{Duration, Instant},
};

struct Input {
    message: Vec<u8>,
    statement: Sha256EcdsaStatement,
}

fn input(i: usize, data: &[u8]) -> Input {
    let mut message: Vec<u8> = (0..448).map(|j| (i + j) as u8).collect();
    for (b, high) in message[1..9]
        .iter_mut()
        .zip(((i >> 8) as u64).to_le_bytes())
    {
        *b ^= high;
    }
    assert_eq!(&Sha256::digest(&message)[..], &data[..32]);
    let statement = Sha256EcdsaStatement {
        log_compressions: 3,
        qx: data[96..128].try_into().unwrap(),
        qy: data[128..160].try_into().unwrap(),
        r: data[32..64].try_into().unwrap(),
        s: data[64..96].try_into().unwrap(),
    };
    Input { message, statement }
}

fn verify_one(key: &PreparedSha256Ecdsa, input: &Input) -> Duration {
    let st = &input.statement;
    let witness = generate_sha256_ecdsa_witness(key, st, &input.message).unwrap();
    let start = Instant::now();
    let commitment = commit_sha256_ecdsa(key, &witness).unwrap();
    let proof = prove_sha256_ecdsa(
        &mut Blake3Transcript::new(),
        key,
        st,
        &witness,
        &commitment,
        4,
    )
    .unwrap();
    let elapsed = start.elapsed();
    verify_sha256_ecdsa(
        &mut Blake3Transcript::new(),
        key,
        st,
        &commitment.commitment,
        &proof,
    )
    .unwrap();
    elapsed
}

fn main() {
    let mut args = std::env::args().skip(1);
    let file = std::fs::read(args.next().expect("INPUTS THREADS CONCURRENCY...")).unwrap();
    assert!(!file.is_empty() && file.len().is_multiple_of(160));
    let inputs: Vec<_> = file
        .chunks_exact(160)
        .enumerate()
        .map(|(i, row)| input(i, row))
        .collect();
    let threads: usize = args.next().unwrap().parse().unwrap();
    assert!(threads > 0);
    let key = &prepare_sha256_ecdsa(3, 100, OuterMode::Split).unwrap();
    assert_eq!(key.message_bytes(), 448);
    println!("threads,concurrency,verified,prove_worker_ms,wall_ms,verified_per_s");
    for concurrency in args.map(|s| s.parse::<usize>().unwrap()) {
        assert!(threads.is_multiple_of(concurrency) && inputs.len().is_multiple_of(concurrency));
        let width = threads / concurrency;
        let pools: Vec<_> = (0..concurrency)
            .map(|_| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(width)
                    .build()
                    .unwrap()
            })
            .collect();
        for (pool, input) in pools.iter().zip(&inputs) {
            pool.install(|| {
                assert_eq!(rayon::current_num_threads(), width);
                verify_one(key, input)
            });
        }
        let now = Instant::now();
        let sum: Duration = thread::scope(|s| {
            let tasks: Vec<_> = pools
                .iter()
                .zip(inputs.chunks_exact(inputs.len() / concurrency))
                .map(|(pool, chunk)| {
                    s.spawn(move || {
                        pool.install(|| chunk.iter().map(|i| verify_one(key, i)).sum::<Duration>())
                    })
                })
                .collect();
            tasks.into_iter().map(|t| t.join().unwrap()).sum()
        });
        let wall = now.elapsed().as_secs_f64();
        println!(
            "{threads},{concurrency},{},{:.6},{:.6},{:.3}",
            inputs.len(),
            sum.as_secs_f64() * 1e3,
            wall * 1e3,
            inputs.len() as f64 / wall
        );
    }
}
