//! BitZ PoC batch benchmark. Arguments are INPUTS THREADS BATCH STREAMS...
//! Each proof covers BATCH different SHA-256 and P-256 verifications.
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
        additional: Vec::new(),
        qx: data[96..128].try_into().unwrap(),
        qy: data[128..160].try_into().unwrap(),
        r: data[32..64].try_into().unwrap(),
        s: data[64..96].try_into().unwrap(),
    };
    Input { message, statement }
}

fn batch(first: usize, records: &[u8]) -> Input {
    let mut items = records
        .chunks_exact(160)
        .enumerate()
        .map(|(j, row)| input(first + j, row));
    let mut result = items.next().unwrap();
    for next in items {
        result.message.extend_from_slice(&next.message);
        let st = next.statement;
        result.statement.additional.push([st.qx, st.qy, st.r, st.s]);
    }
    result
}

fn verify_one(key: &PreparedSha256Ecdsa, input: &Input, check: bool) -> Duration {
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
    if check {
        // Verify the same proof against each independently changed signature.
        for i in 0..=st.additional.len() {
            let mut changed = st.clone();
            if i == 0 {
                changed.s[31] ^= 1;
            } else {
                changed.additional[i - 1][3][31] ^= 1;
            }
            assert!(
                verify_sha256_ecdsa(
                    &mut Blake3Transcript::new(),
                    key,
                    &changed,
                    &commitment.commitment,
                    &proof,
                )
                .is_err(),
                "accepted a changed signature at {i}"
            );
        }
        if !st.additional.is_empty() {
            let mut shortened = st.clone();
            shortened.additional.pop();
            assert!(generate_sha256_ecdsa_witness(key, &shortened, &input.message).is_err());
            assert!(
                verify_sha256_ecdsa(
                    &mut Blake3Transcript::new(),
                    key,
                    &shortened,
                    &commitment.commitment,
                    &proof,
                )
                .is_err()
            );
            // Generate a fresh commitment too, using the wrong signature in the final slot.
            let mut changed = st.clone();
            changed.additional.last_mut().unwrap()[3][31] ^= 1;
            let bad = generate_sha256_ecdsa_witness(key, &changed, &input.message).unwrap();
            let hint = commit_sha256_ecdsa(key, &bad).unwrap();
            if let Ok(bad_proof) =
                prove_sha256_ecdsa(&mut Blake3Transcript::new(), key, &changed, &bad, &hint, 4)
            {
                assert!(
                    verify_sha256_ecdsa(
                        &mut Blake3Transcript::new(),
                        key,
                        &changed,
                        &hint.commitment,
                        &bad_proof,
                    )
                    .is_err()
                );
            }
        }
        eprintln!("validated {} signature slots", st.additional.len() + 1);
    }
    elapsed
}

fn main() {
    let mut args = std::env::args().skip(1);
    let file = std::fs::read(args.next().expect("INPUTS THREADS BATCH STREAMS...")).unwrap();
    assert!(!file.is_empty() && file.len().is_multiple_of(160));
    let threads: usize = args.next().unwrap().parse().unwrap();
    let size: usize = args.next().unwrap().parse().unwrap();
    assert!(threads > 0 && (1..=64).contains(&size) && file.len().is_multiple_of(160 * size));
    let inputs: Vec<_> = file
        .chunks_exact(160 * size)
        .enumerate()
        .map(|(i, rows)| batch(i * size, rows))
        .collect();
    let now = Instant::now();
    let dense_control = std::env::var_os("BITZ_DENSE_CONTROL").is_some();
    assert!(!dense_control || size == 1);
    let key = &prepare_p256_batch(size, dense_control).unwrap();
    assert_eq!(key.message_bytes(), 448 * size);
    let opening = if key.uses_dense_opening() {
        "dense"
    } else {
        "structured"
    };
    eprintln!(
        "size={size} key_s={:.3} opening={opening} source={} assignment={} nonlinear={} linear={}",
        now.elapsed().as_secs_f64(),
        key.live_source_bits(),
        key.live_assignment_bits(),
        key.nonlinear_rows(),
        key.linear_rows()
    );
    println!(
        "threads,streams,batch,opening,proofs,verified,prove_worker_ms,wall_ms,verified_per_s"
    );
    let mut check = true;
    assert!(args.len() > 0, "provide at least one stream count");
    for concurrency in args.map(|s| s.parse::<usize>().unwrap()) {
        assert!(concurrency > 0);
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
                verify_one(key, input, check)
            });
            check = false;
        }
        let now = Instant::now();
        let sum: Duration = thread::scope(|s| {
            let tasks: Vec<_> = pools
                .iter()
                .zip(inputs.chunks_exact(inputs.len() / concurrency))
                .map(|(pool, chunk)| {
                    s.spawn(move || {
                        pool.install(|| {
                            chunk
                                .iter()
                                .map(|i| verify_one(key, i, false))
                                .sum::<Duration>()
                        })
                    })
                })
                .collect();
            tasks.into_iter().map(|t| t.join().unwrap()).sum()
        });
        let wall = now.elapsed().as_secs_f64();
        println!(
            "{threads},{concurrency},{size},{opening},{},{},{:.6},{:.6},{:.3}",
            inputs.len(),
            inputs.len() * size,
            sum.as_secs_f64() * 1e3,
            wall * 1e3,
            (inputs.len() * size) as f64 / wall
        );
    }
}
