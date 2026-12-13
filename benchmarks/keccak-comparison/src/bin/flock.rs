//! Standalone Flock with the upstream Keccak circuit.
use keccak_comparison::{digest, states};
use serde_json::{Value, json};
use std::time::Instant;

// The historical module lived in flock-prover. Supply its imports via the
// engine's public re-exports, with the upstream error type's old spelling.
extern crate self as flock_core;
pub use flock_prover::{
    bits, challenger, field, lincheck, pcs, proof, prover, r1cs, schedule, scratch, union,
};
pub mod verifier {
    pub use flock_prover::verifier::{FlockVerifyError as VerifyError, verify_ligerito_union};
}
#[allow(dead_code)]
#[path = "../../target/flock-encoder/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../../target/flock-encoder/keccak.rs"]
mod keccak;

use flock_prover::{
    challenger::FsChallenger,
    field::F128,
    merkle::HashKind,
    pcs::{
        PcsParams,
        ligerito::{LigeritoProfile, LigeritoSecurityConfig, embedded_security_config},
    },
    prover::{UnionSlotProverInput, prove_fast_ligerito_union, prove_fast_ligerito_union_ag},
    r1cs::WitnessLayout,
    schedule::{Registry, TableType},
    union::UnionInstance,
    verifier::{verify_ligerito_union, verify_ligerito_union_ag},
};

const DOMAIN: &[u8] = b"flock-lig-keccak-v0";

// Read the actual z rows passed to Flock, with no separate circuit execution.
fn endpoint(z: &[F128], count: usize, row: usize, bit_base: usize) -> [u64; 25] {
    std::array::from_fn(|i| {
        let w = z[(bit_base / 128 + i / 2) * count + row];
        if i % 2 == 0 { w.lo } else { w.hi }
    })
}

fn median(runs: &[Value], key: &str) -> Value {
    let mut samples: Vec<_> = runs[1..].iter().map(|r| r[key].clone()).collect();
    samples.sort_by(|a, b| a.as_f64().unwrap().total_cmp(&b.as_f64().unwrap()));
    samples[samples.len() / 2].clone()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut log_count, mut repeats, mut ag) = (12usize, 7usize, true);
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        match key.as_str() {
            "--log-count" => log_count = args.next().ok_or("log count")?.parse()?,
            "--repeats" => repeats = args.next().ok_or("repeats")?.parse()?,
            "--zerocheck" => {
                ag = match args.next().as_deref() {
                    Some("ag") => true,
                    Some("rs") => false,
                    _ => return Err("expected ag or rs".into()),
                }
            }
            _ => return Err(format!("unknown option {key}").into()),
        }
    }
    assert!((12..=16).contains(&log_count) && repeats > 0);
    let threads: usize = std::env::var("RAYON_NUM_THREADS")?.parse()?;
    assert!(matches!(threads, 1 | 10));
    assert_eq!(rayon::current_num_threads(), threads);
    let count = 1usize << log_count;

    // Same one-slot registry as the upstream KeccakSetup without an additional
    // scratch prewarm. The normal run 0 is the only warm-up.
    let mut circuit = keccak::build_block_r1cs(log_count);
    circuit.layout = WitnessLayout::BatchMajor;
    let mut table = TableType::from_block_r1cs(&circuit);
    table.const_pin = Some(keccak::Z_CONST);
    let registry = Registry::new(vec![table], log_count);
    let union = UnionInstance::new(&registry, vec![count]);
    let m = union.dense_m();
    let profile = LigeritoProfile::Fast;
    let toml = embedded_security_config(m, profile).ok_or("missing Fast config")?;
    let config = LigeritoSecurityConfig::from_toml_str(toml)?;
    assert_eq!(config.m, m);
    let rates: Vec<_> = config.levels.iter().map(|l| l.log_inv_rate).collect();
    assert_eq!(&rates[..], &[1, 4, 7, 10][..rates.len()]);
    assert_eq!(config.initial_k, 6);
    if m == 28 {
        assert_eq!(rates.len(), 3);
    }
    if m == 32 {
        assert_eq!(rates.len(), 4);
    }
    let log_batch_size = config.initial_k;
    let pcs = PcsParams {
        m,
        profile,
        log_inv_rate: 1,
        log_batch_size,
        num_lanes: union.commit_lanes(log_batch_size),
        merkle_hash: config.merkle_hash()?,
    };
    assert_eq!(pcs.merkle_hash, HashKind::Blake3);
    let zc = union.zerocheck_grinding(pcs.zerocheck_grinding());
    let lc = pcs.lincheck_grinding();
    let lincheck = &keccak::KeccakLincheckCircuit;
    let mut runs = Vec::new();
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        let inputs = states(log_count, run);
        let input_hash = digest(&inputs);
        let start = Instant::now();
        let bits: Vec<_> = inputs.iter().map(keccak::lanes_to_state).collect();
        let convert_ms = start.elapsed().as_secs_f64() * 1000.;
        let witness = keccak::generate_witness_batch_major(&bits, log_count);
        let witness_ms = start.elapsed().as_secs_f64() * 1000.;
        drop(bits);

        // Transcript-independent audit, deliberately outside the timings.
        let mut outputs = Vec::with_capacity(count);
        for (i, &input) in inputs.iter().enumerate() {
            let actual = endpoint(&witness.0, count, i, keccak::STATE24_BIT_BASE);
            assert_eq!(
                endpoint(&witness.0, count, i, keccak::STATE0_BIT_BASE),
                input
            );
            let mut expected = input;
            keccak256::keccak_f(&mut expected);
            assert_eq!(actual, expected, "wrong output row {i} in run {run}");
            outputs.push(actual);
        }
        let output_hash = digest(&outputs);
        drop((inputs, outputs));
        let slots = vec![UnionSlotProverInput::new(witness, lincheck)];
        let mut ch = FsChallenger::new(DOMAIN);
        macro_rules! measure {
            ($prove:ident, $verify:ident) => {{
                let start = Instant::now();
                let (proof, commitment, claim) = $prove(&union, &pcs, slots, &mut ch);
                let union_ms = start.elapsed().as_secs_f64() * 1000.;
                let mut ch = FsChallenger::new(DOMAIN);
                let start = Instant::now();
                let checked = $verify(&union, &[lincheck], &commitment, &proof, &pcs, &mut ch)
                    .map_err(|e| format!("verification failed at run {run}: {e:?}"))?;
                let verify_ms = start.elapsed().as_secs_f64() * 1000.;
                assert_eq!(checked, claim);
                let proof_bytes = bincode::serialized_size(&(&commitment, &proof))?;
                let pcs_bytes = bincode::serialized_size(&proof.pcs_open)?;
                json!({
                    "run": run, "verified": true, "checked_outputs": count,
                    "input_hash": input_hash, "output_hash": output_hash,
                    "witness_ms": witness_ms, "convert_ms": convert_ms,
                    "union_ms": union_ms, "prove_ms": witness_ms + union_ms,
                    "verify_ms": verify_ms, "proof_bytes": proof_bytes,
                    "commitment_bytes": bincode::serialized_size(&commitment)?,
                    "pcs_bytes": pcs_bytes, "other_bytes": proof_bytes - pcs_bytes,
                })
            }};
        }
        runs.push(if ag {
            measure!(prove_fast_ligerito_union_ag, verify_ligerito_union_ag)
        } else {
            measure!(prove_fast_ligerito_union, verify_ligerito_union)
        });
    }
    // Flock's [prove_union] witgen times assembly of the prebuilt single slot.
    // Add it to witness_ms when reading traces, not to the wall total again.
    let bits_per_lane = 1usize << (m - log_batch_size);
    println!(
        "{}",
        json!({
            "backend": if ag { "flock-ag" } else { "flock-rs" },
            "instances": count, "threads": threads, "repeats": repeats,
            "log_inv_rate": pcs.log_inv_rate, "log_batch_size": log_batch_size,
            "block_log": keccak::K_LOG, "rows_log": log_count, "address_bits": registry.m_total(),
            "committed_bits_log": m, "useful_bits_per_permutation": keccak::USEFUL_BITS,
            "dense_bits_per_permutation": union.dense_words() * 128 / count,
            "committed_bits_per_permutation": pcs.num_lanes.unwrap() * bits_per_lane / count,
            "pcs_params": pcs, "embedded_config": config, "embedded_toml": toml,
            "opening_grinding": format!("{:?}", pcs.opening_grinding()),
            "zerocheck_grinding": format!("{zc:?}"), "lincheck_grinding": format!("{lc:?}"),
            "grinding_bits": {
                "zc_initial": zc.initial_bits(union.m_bool()),
                "zc_skip": if ag { zc.ag_round_one_bits() } else { zc.skip_bits() },
                "zc_round": zc.multilinear_round_bits(),
                "lc_skip": if ag { lc.ag_skip_bits(keccak::K_SKIP) } else { lc.skip_bits(keccak::K_SKIP) },
                "lc_alpha": lc.alpha_bits(), "lc_beta": lc.beta_bits(),
                "lc_round": lc.multilinear_round_bits(),
            },
            "prove_ms": median(&runs, "prove_ms"), "verify_ms": median(&runs, "verify_ms"),
            "proof_bytes": median(&runs, "proof_bytes"), "runs": runs,
        })
    );
    Ok(())
}
