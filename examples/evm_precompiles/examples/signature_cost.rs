//! Prove batches of valid P256VERIFY and ECRECOVER precompile calls through
//! the same key. Inputs and expected return data are public. The first
//! trial warms up each batch. Signing and key setup are outside the timers.
//!
//! Use THREADS TRIALS BATCH... to measure repeated proofs of a fixed batch.
//! Use THREADS stream WORKLOAD COUNT BATCH... to consume COUNT signatures
//! once per batch size. The warm-up replays just the first batch.
//! Set P256_INPUTS to export the public 160-byte records to a new file.
//! The command "fixtures COUNT" only exports these records.
//! For concurrent streams SIGNATURE_OFFSET selects the first fixture.
//! SIGNATURE_SYNC makes each warmed stream wait for one byte on stdin.
//! SIGNATURE_GROUP_SIZE assigns one slice of each consecutive group to
//! this process and makes it wait for a fresh byte before every proof.
use evm::{Coordinator, Precompile};
use program::{GUARD, OFFSET, START, WORDS};
use rcs::{
    Statement, Verifier,
    dsl::build::Program,
    verifier::{Profile, Wg2, pack_wg2},
};
use sha2::{Digest, Sha256};
use sha3::Digest as _;
use std::time::Instant;

#[derive(Clone)]
struct Call {
    request: Vec<u64>,
    response: Vec<u64>,
}

fn limbs(buf: &[u8]) -> impl Iterator<Item = u64> + '_ {
    buf.as_chunks::<8>()
        .0
        .iter()
        .copied()
        .map(u64::from_le_bytes)
}

fn call(which: Precompile, gas: u64, data: &[u8], output: [u8; 32]) -> Call {
    let mut ram = [0xddu8; 32 * WORDS];
    ram[START..][..data.len()].copy_from_slice(data);
    let mut request = vec![0x1100, which as u64, gas, data.len() as u64, 32];
    request.extend(limbs(&ram));
    let mut out = [GUARD as u8; 32 * WORDS];
    out[OFFSET..][..32].copy_from_slice(&output);
    let mut response = vec![0x1101, 0, 1, 0, 0, 0, 32, 0, 0, 0];
    response.extend(limbs(&out));
    Call { request, response }
}

#[derive(Default)]
struct Fixtures {
    p256: Vec<Call>,
    hashed: Vec<Call>,
    recover: Vec<Call>,
    public: Vec<u8>,
}

// The first input matches the BitZ P-256 benchmark with eight SHA-256
// compressions. The precompile itself receives only the digest.
fn fixtures(indices: impl Iterator<Item = usize>) -> Fixtures {
    use p256::ecdsa::{Signature, SigningKey, signature::Signer};
    let mut f = Fixtures::default();
    for i in indices {
        let mut msg: Vec<u8> = (0..448).map(|j| (j + i) as u8).collect();
        // Keep the low byte in msg[0] and distinguish indices beyond 255.
        for (dst, b) in msg[1..9].iter_mut().zip(((i >> 8) as u64).to_le_bytes()) {
            *dst ^= b;
        }
        let digest = Sha256::digest(&msg);
        let test_key = [(i % 100 + 7) as u8; 32];
        let key = SigningKey::from_slice(&test_key).unwrap();
        let sig: Signature = key.sign(&msg);
        let pk = key.verifying_key().to_encoded_point(false);
        let data = [&digest[..], &sig.to_bytes(), &pk.as_bytes()[1..]].concat();
        f.public.extend_from_slice(&data);
        let mut ok = [0; 32];
        ok[31] = 1;
        let verify = call(Precompile::P256Verify, 6900, &data, ok);
        // In the combined case the public SHA output equals the public
        // digest in the P256VERIFY input, both bound by a single proof.
        f.hashed
            .push(call(Precompile::Sha256, 60 + 12 * 14, &msg, digest.into()));
        f.hashed.push(verify.clone());
        f.p256.push(verify);
        let key = k256::ecdsa::SigningKey::from_slice(&test_key).unwrap();
        let (sig, id) = key.sign_prehash_recoverable(&digest).unwrap();
        assert!(id.to_byte() <= 1);
        let mut v = [0u8; 32];
        v[31] = 27 + id.to_byte();
        let data = [&digest[..], &v, &sig.to_bytes()].concat();
        let pk = key.verifying_key().to_encoded_point(false);
        let hash = sha3::Keccak256::digest(&pk.as_bytes()[1..]);
        let mut address = [0; 32];
        address[12..].copy_from_slice(&hash[12..]);
        f.recover
            .push(call(Precompile::EcRecover, 3000, &data, address));
    }
    f
}

fn elapsed(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn measure(key: &Verifier, calls: &[Call], threads: usize, warmup: bool) -> String {
    let mut st = Statement {
        counts: vec![],
        left: calls
            .iter()
            .flat_map(|c| [c.request.clone(), c.response.clone()])
            .collect(),
        right: vec![],
        log_inv_rate: 1,
    };
    let full = Instant::now();
    let mut rows = Vec::new();
    for call in calls {
        let (batch, []) = witness::wg1(
            &mut Coordinator::default(),
            call.request[1..].try_into().unwrap(),
        );
        rows.extend(batch);
    }
    let w = writer::write(writer::allocate(
        &rows,
        threads,
        &writer::BalancedStaticScheduler,
    ));
    drop(rows);
    let witness_ms = elapsed(full);
    let t = Instant::now();
    st.counts = w
        .components
        .iter()
        .map(|c| u32::try_from(c.count).unwrap())
        .collect();
    let (header, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let packing = elapsed(t);
    let t = Instant::now();
    let proof = key
        .prove_wg2(
            &st,
            &header,
            words,
            Wg2 {
                components: &w.components,
                images: &w.images,
                tuple_bits: &writer::TUPLE_BITS,
            },
        )
        .unwrap();
    let prover = elapsed(t);
    drop(w);
    let t = Instant::now();
    key.verify(&st, &header, &proof).unwrap();
    let verify = elapsed(t);
    let total = elapsed(full);
    let products: u32 = st
        .counts
        .iter()
        .zip(&key.program().components)
        .filter(|(_, c)| c.mul256)
        .map(|(&n, _)| n)
        .sum();
    if warmup {
        st.left[1][10 + OFFSET / 8] ^= 1 << (8 * (OFFSET % 8));
        assert!(key.verify(&st, &header, &proof).is_err());
        st.left[1][10 + OFFSET / 8] ^= 1 << (8 * (OFFSET % 8));
    }

    format!(
        "{witness_ms:.6},{packing:.6},{prover:.6},{verify:.6},{total:.6},{products},{}",
        proof.len()
    )
}

fn export_public(f: &Fixtures) {
    use std::io::Write;
    let path = std::env::var_os("P256_INPUTS").expect("set P256_INPUTS to a new file");
    std::fs::File::create_new(path)
        .unwrap()
        .write_all(&f.public)
        .unwrap();
}

fn main() {
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}

fn wait_for_group() {
    use std::io::{Read, Write};
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
}

fn run() {
    let mut args = std::env::args().skip(1);
    let usage = "signature_cost THREADS (TRIALS | stream WORKLOAD COUNT) BATCH...";
    let first = args.next().expect(usage);
    if first == "fixtures" {
        let count: usize = args.next().expect("fixtures COUNT").parse().unwrap();
        assert!(count > 0 && args.next().is_none());
        return export_public(&fixtures(0..count));
    }
    let threads: usize = first.parse().expect(usage);
    let mode = args.next().expect(usage);
    let stream = (mode == "stream").then(|| args.next().expect(usage));
    let count: usize = if stream.is_some() {
        args.next().expect(usage)
    } else {
        mode
    }
    .parse()
    .expect(usage);
    let batches: Vec<usize> = args.map(|x| x.parse().expect(usage)).collect();
    assert!(
        threads > 0
            && count > 0
            && !batches.is_empty()
            && batches
                .iter()
                .all(|&n| n > 0 && (stream.is_none() || count.is_multiple_of(n))),
        "{usage}"
    );
    if let Some(workload) = &stream {
        assert!(
            matches!(workload.as_str(), "p256" | "sha256-p256" | "recover"),
            "unknown workload"
        );
    }
    parallel::set_num_threads(threads);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .unwrap();
    eprintln!(
        "LeanVM={} Rayon={}",
        parallel::num_threads(),
        rayon::current_num_threads()
    );
    let first: usize = std::env::var("SIGNATURE_OFFSET")
        .map(|s| s.parse().expect("invalid SIGNATURE_OFFSET"))
        .unwrap_or(0);
    let sync = std::env::var_os("SIGNATURE_SYNC").is_some();
    let group = std::env::var("SIGNATURE_GROUP_SIZE")
        .ok()
        .map(|s| s.parse::<usize>().expect("invalid SIGNATURE_GROUP_SIZE"));
    assert!(
        stream.is_some() || (first == 0 && !sync && group.is_none()),
        "offset and synchronization require stream mode"
    );
    let f = if let Some(size) = group {
        let [batch] = batches[..] else {
            panic!("synchronized groups require one batch size");
        };
        assert!(size.is_multiple_of(batch) && first.checked_add(batch).unwrap() <= size);
        let groups = count / batch;
        // The slice stays at the same offset in every group. The launcher
        // checks the reconstructed records against the entire input file.
        let end = groups.checked_mul(size).unwrap();
        fixtures((0..end).step_by(size).flat_map(|base| {
            let start = base + first;
            start..start + batch
        }))
    } else {
        let n = if stream.is_some() {
            count
        } else {
            *batches.iter().max().unwrap()
        };
        fixtures(first..first.checked_add(n).unwrap())
    };
    if std::env::var_os("P256_INPUTS").is_some() {
        export_public(&f);
    }
    let t = Instant::now();
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let key = Verifier::vspark(&p, Profile::default()).unwrap();
    eprintln!("setup_ms={:.4}", elapsed(t));
    println!(
        "workload,count,trial,witness_ms,pack_ms,prove_ms,verify_ms,total_ms,mul256,proof_bytes"
    );
    for n in batches {
        for (kind, all, width) in [
            ("p256", &f.p256, n),
            ("sha256-p256", &f.hashed, 2 * n),
            ("recover", &f.recover, n),
        ] {
            if stream.as_ref().is_some_and(|wanted| wanted != kind) {
                continue;
            }
            let warm = measure(&key, &all[..width], threads, true);
            println!("{kind},{n},0,{warm}");
            let trials = if stream.is_some() { count / n } else { count };
            if sync || group.is_some() {
                wait_for_group();
            }
            let start = Instant::now();
            for i in 0..trials {
                if i > 0 && group.is_some() {
                    wait_for_group();
                }
                let offset = if stream.is_some() { i * width } else { 0 };
                let row = measure(&key, &all[offset..offset + width], threads, false);
                println!("{kind},{n},{},{row}", i + 1);
            }
            let ms = elapsed(start);
            eprintln!(
                "{kind} batch={n} signatures={} wall_ms={ms:.6} verified_per_s={:.3}",
                n * trials,
                1000.0 * (n * trials) as f64 / ms
            );
        }
    }
}
