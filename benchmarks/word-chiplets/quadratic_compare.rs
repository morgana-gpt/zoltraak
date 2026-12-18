//! Conditional local proofs: old Boolean Rs64 versus word AND/Add Rs64.
//! No commitment, matrix transport, final opening or PCS is timed or claimed.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use primitives::transcript::ProverState;
use rcs::{
    Digest, E,
    dsl::Builder,
    verifier::axis_bench::quadratic::{Prepared, evaluate_word_ports},
    word_chiplets::{add64, and64},
};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn data_hash(rows: &[Vec<u64>]) -> String {
    let mut hash = primitives::hash::Hasher::new();
    hash.update(&(rows.len() as u64).to_le_bytes());
    for row in rows {
        hash.update(&(row.len() as u64).to_le_bytes());
        for &word in row {
            hash.update(&word.to_le_bytes());
        }
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn layer(relation: &str) -> rcs::description::Layer {
    let mut b = Builder::new(3);
    let (a, c, d) = (b.input(0), b.input(1), b.input(2));
    if relation == "add" {
        b.assert_add(a, c, d, 64);
    } else {
        for i in 0..64 {
            b.assert_bit_product(a.bit(i), c.bit(i), d.bit(i));
        }
    }
    let entry = Builder::new(1);
    rcs::dsl::Program::compile(
        1,
        vec![b.finish_permutation(&[]), entry.finish(&[]).word_frame()],
    )
    .unwrap()
    .source
    .components[0]
        .local_r1cs()
        .unwrap()
        .clone()
}
fn frames(relation: &str, count: usize, salt: u64) -> Vec<Vec<u64>> {
    (0..count)
        .map(|i| {
            let a = mix((i as u64) ^ salt.wrapping_mul(0x9e3779b97f4a7c15));
            let raw = mix(a ^ 0xabcdef0123456789);
            let b = if relation == "add" {
                (u128::from(raw) % (u128::from(u64::MAX) - u128::from(a) + 1)) as u64
            } else {
                raw
            };
            let c = if relation == "add" {
                a.checked_add(b).unwrap()
            } else {
                a & b
            };
            vec![a, b, c]
        })
        .collect()
}
fn ports(relation: &str, rows: &[Vec<u64>]) -> Vec<Vec<u64>> {
    (0..if relation == "add" { 5 } else { 3 })
        .map(|port| {
            rows.iter()
                .map(|row| match port {
                    0..=2 => row[port],
                    3 => 0,
                    _ => row[0] ^ row[1] ^ row[2],
                })
                .collect()
        })
        .collect()
}
fn contexts(relation: &str, mode: &str, salt: u64) -> (Digest, Digest) {
    let iv = Digest([0x53; 32]);
    let mut context = [0x69; 32];
    context[..8].copy_from_slice(&salt.to_le_bytes());
    context[8] = u8::from(relation == "add");
    context[9] = u8::from(mode == "word");
    (iv, Digest(context))
}
fn prove_word(
    relation: &str,
    ports: &[Vec<u64>],
    ps: &mut ProverState,
) -> Outcome<(E, Vec<rcs::word_chiplets::bit_bridge::WordFunctional>)> {
    if relation == "add" {
        let claim = add64::prove(std::array::from_fn(|i| ports[i].as_slice()), ps)?;
        Ok((claim.target, claim.ports.to_vec()))
    } else {
        let claim = and64::prove(std::array::from_fn(|i| ports[i].as_slice()), ps)?;
        Ok((claim.target, claim.ports.to_vec()))
    }
}
fn read_word(
    relation: &str,
    count: usize,
    proof: &[u8],
    iv: Digest,
    context: Digest,
) -> Outcome<(E, Vec<rcs::word_chiplets::bit_bridge::WordFunctional>)> {
    let mut t = leanvm_verifier::transcript::Transcript::new(proof, iv, context, true);
    let claim = if relation == "add" {
        let claim = add64::read(count, &mut t)?;
        (claim.target, claim.ports.to_vec())
    } else {
        let claim = and64::read(count, &mut t)?;
        (claim.target, claim.ports.to_vec())
    };
    t.finish()?;
    Ok(claim)
}
fn word_accepts(
    relation: &str,
    ports: &[Vec<u64>],
    proof: &[u8],
    iv: Digest,
    context: Digest,
) -> bool {
    read_word(relation, ports[0].len(), proof, iv, context).is_ok_and(|(target, claim)| {
        evaluate_word_ports(&claim, &ports.iter().map(Vec::as_slice).collect::<Vec<_>>())
            .is_ok_and(|v| v == target)
    })
}
fn old_accepts(prepared: &Prepared, proof: &[u8], iv: Digest, context: Digest) -> bool {
    prepared.read(proof, iv, context).is_ok_and(|claim| {
        prepared
            .evaluate_endpoint(&claim)
            .is_ok_and(|value| value == claim.value)
    })
}
fn controls(relation: &str) -> Outcome<Value> {
    let count = 257;
    let source = layer(relation);
    let rows = frames(relation, count, 99);
    let prepared = Prepared::new(&source, &rows, true)?;
    let raw = ports(relation, &rows);
    let (iv, context) = contexts(relation, "old", 99);
    let mut ps = ProverState::new(iv.words(), context.words());
    prepared.prove(&mut ps)?;
    let old_proof = ps.into_proof();
    assert!(old_accepts(&prepared, &old_proof, iv, context));
    let (iv2, context2) = contexts(relation, "word", 99);
    let mut ps = ProverState::new(iv2.words(), context2.words());
    prove_word(relation, &raw, &mut ps)?;
    let word_proof = ps.into_proof();
    assert!(word_accepts(relation, &raw, &word_proof, iv2, context2));
    let mut controls = vec![];
    for mode in ["old", "word"] {
        let proof = if mode == "old" {
            &old_proof
        } else {
            &word_proof
        };
        let (iv, context) = contexts(relation, mode, 99);
        let accepts = |bytes: &[u8], ctx: Digest| {
            if mode == "old" {
                old_accepts(&prepared, bytes, iv, ctx)
            } else {
                word_accepts(relation, &raw, bytes, iv, ctx)
            }
        };
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!accepts(&trailing, context));
        controls.push(format!("{mode}: trailing byte"));
        assert!(!accepts(&proof[..proof.len() - 1], context));
        controls.push(format!("{mode}: truncated proof"));
        let mut changed = proof.clone();
        let middle = changed.len() / 2;
        changed[middle] ^= 1;
        assert!(!accepts(&changed, context));
        controls.push(format!("{mode}: altered proof"));
        let mut wrong = context;
        wrong.0[31] ^= 1;
        assert!(!accepts(proof, wrong));
        controls.push(format!("{mode}: wrong context"));
    }
    let mut bad = rows.clone();
    bad[128][2] ^= 1;
    assert!(Prepared::new(&source, &bad, true).is_err());
    let invalid = Prepared::new(&source, &bad, false)?;
    let mut ps = ProverState::new(iv.words(), context.words());
    invalid.prove(&mut ps)?;
    assert!(!old_accepts(&invalid, &ps.into_proof(), iv, context));
    controls.push("old: generated false result with matching endpoint data".into());
    let bad_ports = ports(relation, &bad);
    let mut ps = ProverState::new(iv2.words(), context2.words());
    if prove_word(relation, &bad_ports, &mut ps).is_ok() {
        assert!(!word_accepts(
            relation,
            &bad_ports,
            &ps.into_proof(),
            iv2,
            context2
        ));
        controls.push("word: generated false result with matching endpoint data".into());
    } else {
        controls.push("word: false result refused by producer before a complete proof".into());
    }
    // A valid local transcript cannot be attached to different original data.
    assert!(!old_accepts(&invalid, &old_proof, iv, context));
    assert!(!word_accepts(
        relation,
        &bad_ports,
        &word_proof,
        iv2,
        context2
    ));
    controls.push("old: original endpoint data changed".into());
    controls.push("word: original endpoint data changed".into());
    if relation == "add" {
        for port in [3, 4] {
            let mut bad = raw.clone();
            bad[port][17] ^= 1;
            let mut ps = ProverState::new(iv2.words(), context2.words());
            if prove_word(relation, &bad, &mut ps).is_ok() {
                assert!(!word_accepts(
                    relation,
                    &bad,
                    &ps.into_proof(),
                    iv2,
                    context2
                ));
                controls.push(format!("word: generated false carry/residual port {port}"));
            } else {
                controls.push(format!("word: false carry/residual port {port} refused by producer before a complete proof"));
            }
        }
    }
    Ok(json!({"count":count,"accepted_valid_old_and_word":true,"rejecting_controls":controls}))
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: local-quadratic-compare FRESH_OUTPUT_DIR COUNT".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    let count: usize = args[1].parse()?;
    if count < 64 || !count.is_power_of_two() || count > 1 << 20 {
        return Err("COUNT must be a power of two in64..2^20".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let mut samples = vec![];
    for salt in 0..5u64 {
        for relation in if salt % 2 == 0 {
            ["and", "add"]
        } else {
            ["add", "and"]
        } {
            let started = Instant::now();
            let rows = frames(relation, count, salt);
            let generation_ms = ms(started);
            let source_data_keccak256 = data_hash(&rows);
            let source = layer(relation);
            assert_eq!(source.left.len(), if relation == "add" { 65 } else { 64 });
            let prepared = Prepared::new(&source, &rows, true)?;
            let started = Instant::now();
            let raw = ports(relation, &rows);
            let port_preparation_ms = ms(started);
            let word_ports_keccak256 = data_hash(&raw);
            for mode in if salt % 2 == 0 {
                ["old", "word"]
            } else {
                ["word", "old"]
            } {
                let (iv, context) = contexts(relation, mode, salt);
                let mut ps = ProverState::new(iv.words(), context.words());
                let profile = trace_profile::Profile::default();
                let started = Instant::now();
                let (old_claim, word_claim) =
                    tracing::subscriber::with_default(profile.clone(), || -> Outcome<_> {
                        if mode == "old" {
                            Ok((Some(prepared.prove(&mut ps)?), None))
                        } else {
                            Ok((None, Some(prove_word(relation, &raw, &mut ps)?)))
                        }
                    })?;
                let local_prove_ms = ms(started);
                let proof = ps.into_proof();
                let started = Instant::now();
                let read = if mode == "old" {
                    let claim = prepared.read(&proof, iv, context)?;
                    assert_eq!(Some(&claim), old_claim.as_ref());
                    (Some(claim), None)
                } else {
                    let claim = read_word(relation, count, &proof, iv, context)?;
                    assert_eq!(Some(&claim), word_claim.as_ref());
                    (None, Some(claim))
                };
                let local_verify_ms = ms(started);
                let started = Instant::now();
                if let Some(claim) = read.0 {
                    assert_eq!(prepared.evaluate_endpoint(&claim)?, claim.value);
                }
                if let Some((target, claim)) = read.1 {
                    assert_eq!(
                        evaluate_word_ports(
                            &claim,
                            &raw.iter().map(Vec::as_slice).collect::<Vec<_>>()
                        )?,
                        target
                    );
                }
                let endpoint_oracle_ms = ms(started);
                let file = format!("{relation}-{mode}-{salt}.proof");
                std::fs::write(out.join("proofs").join(&file), &proof)?;
                let sample = json!({"relation":relation,"mode":mode,"count":count,"salt":salt,"warmup":salt==0,
                    "generation_ms":generation_ms,"old_preparation":prepared.preparation,"port_preparation_ms":port_preparation_ms,
                    "source_data_keccak256":source_data_keccak256,"word_ports_keccak256":word_ports_keccak256,
                    "local_prove_ms":local_prove_ms,"local_verify_ms":local_verify_ms,"endpoint_oracle_ms":endpoint_oracle_ms,
                    "proof_bytes":proof.len(),"proof_file":file,"accepted":true,
                    "spans":profile.report(),"span_tree":profile.tree_report()});
                eprintln!(
                    "{}",
                    json!({"relation":relation,"mode":mode,"salt":salt,"local_prove_ms":local_prove_ms})
                );
                samples.push(sample);
                std::fs::write(
                    out.join("samples.json"),
                    serde_json::to_vec_pretty(&samples)?,
                )?;
            }
        }
    }
    let controls = vec![controls("and")?, controls("add")?];
    std::fs::write(
        out.join("controls.json"),
        serde_json::to_vec_pretty(&controls)?,
    )?;
    std::fs::write(
        out.join("metadata.json"),
        serde_json::to_vec_pretty(&json!({
            "scope":"conditional local Fiat-Shamir reduction; known original-data endpoint oracle; no commitment/transport/PCS",
            "workers":{"native":parallel::num_threads(),"rayon":rayon::current_num_threads()},"allocator":"System",
            "count":count,"field":"GF(2^128), same pinned production Rs64 security and grinding",
            "warmups":1,"measured_salts":4,"balanced_order":true,
            "old":{"packing":"64 instances per u64","and_rows":64,"add_rows":65,"add_padded_rows":128,
            "physical_abc_note":"ragged storage retains real rows; padding128 is the logical row cube, not2x initial data",
                "normalization_rounds":6,"common_native_bus_keccak_branches":"absent; Boolean production kernels retained"},
            "word":{"packing":"64 within-word bits per u64","and_products":64,"add_products":64,"add_linear_boundary_checks":1,
                "normalization":"actual unmodified and64/add64 raw slice binding and local Phi/grind"},
            "native_and_word_core":"production Rs64 message/fold plus all remaining cubic rounds; decomposed spans retained",
            "nonclaims":["not an end-to-end prover comparison","not a PCS/commitment proof","not a new production protocol"]
        }))?,
    )?;
    Ok(())
}
