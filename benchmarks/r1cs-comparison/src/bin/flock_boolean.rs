//! Flock on its own on the mixing circuit of `examples/boolean.rs`: one gate
//! type, no bus, no boundary gates and no lowering. Set `RAYON_NUM_THREADS`
//! for the thread count and `PCS_TRACE=1` for Flock's phase times on stderr.
use flock_prover::{
    challenger::FsChallenger,
    circuit::boolean::{
        BooleanGate, CircuitBuilder, ColumnRole, ColumnSchema, ColumnVisitor, LinearExpr, Var,
    },
    circuit::builder::GateType,
    field::F128,
    lincheck::LincheckCircuit,
    merkle::HashKind,
    pcs::{
        PcsParams,
        ligerito::{LigeritoProfile, embedded_initial_k_or_default},
    },
    prover::{
        UnionSlotProverInput, prove_fast_ligerito_union, prove_fast_ligerito_union_ag,
    },
    schedule::Registry,
    union::{MIN_DENSE_M, UnionInstance},
    verifier::{verify_ligerito_union, verify_ligerito_union_ag},
};
use serde_json::json;
use std::time::Instant;

struct Schema(Vec<(&'static str, ColumnRole, usize, usize)>);

impl ColumnSchema for Schema {
    type Cols<T> = Vec<Vec<T>>;
    fn columns<V: ColumnVisitor>(&self, v: &mut V) -> Vec<Vec<V::Value>> {
        self.0
            .iter()
            .map(|(name, role, width, align)| v.bits(name, role.clone(), *width, *align))
            .collect()
    }
}

/// XOR of two sorted term lists, equal terms cancelling.
fn xor(a: &[usize], b: &[usize]) -> Vec<usize> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(a.len() + b.len());
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => {
                out.push(a[i]);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                out.push(b[j]);
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut log_count, mut rounds, mut repeats) = (12usize, 32usize, 5usize);
    let mut ag = cfg!(target_arch = "aarch64");
    let mut log_inv_rate = 1usize;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        match key.as_str() {
            "--log-count" => log_count = args.next().ok_or("log count")?.parse()?,
            "--rounds" => rounds = args.next().ok_or("rounds")?.parse()?,
            "--repeats" => repeats = args.next().ok_or("repeats")?.parse()?,
            "--log-inv-rate" => log_inv_rate = args.next().ok_or("rate")?.parse()?,
            "--zerocheck" => ag = args.next().ok_or("zerocheck")? == "ag",
            _ => return Err(format!("unknown option {key}").into()),
        }
    }
    let count = 1usize << log_count;
    let products = 64 * rounds;

    // Bits 0..64 are the input word, the rest are the AND outputs in order.
    let schema = Schema(vec![
        ("x", ColumnRole::Input, 128, 128),
        ("w", ColumnRole::Witness, products, 1),
    ]);
    let compiled = CircuitBuilder::compile(schema, |b, columns| {
        let vars: Vec<Var> = columns[0][..64]
            .iter()
            .chain(&columns[1])
            .copied()
            .collect();
        let expr = |b: &mut CircuitBuilder, terms: &[usize]| -> LinearExpr {
            let items: Vec<LinearExpr> = terms.iter().map(|&t| vars[t].into()).collect();
            match items.len() {
                0 => b.zero(),
                1 => items[0],
                _ => b.xor(items),
            }
        };
        let mut x: Vec<Vec<usize>> = (0..64).map(|i| vec![i]).collect();
        let mut next = 64;
        for _ in 0..rounds {
            x = (0..64)
                .map(|i| {
                    let other = xor(&x[(i + 7) % 64], &x[(i + 13) % 64]);
                    let (lhs, rhs) = (expr(b, &x[i]), expr(b, &other));
                    b.define_and(vars[next], lhs, rhs);
                    next += 1;
                    xor(&[next - 1], &x[(i + 1) % 64])
                })
                .collect();
        }
    });

    // Flock's smallest commitment is 2^22 bits, so the address space holds that many.
    let mut nu = log_count.max(3);
    let (gate, registry) = loop {
        let gate = BooleanGate::new("mixer", compiled.circuit(), &["x"], &[], nu)
            .map_err(|e| format!("{e:?}"))?
            .with_zeroed_linear_words();
        let registry = Registry::new(vec![gate.table()], nu);
        if registry.m_total() >= MIN_DENSE_M {
            break (gate, registry);
        }
        nu += MIN_DENSE_M - registry.m_total();
    };
    let union = UnionInstance::new(&registry, vec![count]);
    // Flock ties the rate to its profile: 1/2 is Fast and 1/4 is Slim.
    let profile = match log_inv_rate {
        1 => LigeritoProfile::Fast,
        2 => LigeritoProfile::Slim,
        _ => return Err("Flock ships rates 1/2 and 1/4".into()),
    };
    let log_batch_size = embedded_initial_k_or_default(union.dense_m(), profile);
    let pcs = PcsParams {
        m: union.dense_m(),
        log_inv_rate,
        log_batch_size,
        profile,
        num_lanes: union.commit_lanes(log_batch_size),
        merkle_hash: HashKind::Blake3,
    };
    // Every run proves a different input, so no run repeats another's proof of work.
    let inputs: Vec<Vec<Box<[F128]>>> = (0..=repeats)
        .map(|run| {
            (0..count)
                .map(|i| {
                    let cell = ((i + 1 + run * count) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                    vec![F128::new(cell, 0)].into_boxed_slice()
                })
                .collect()
        })
        .collect();
    let lincheck: &dyn LincheckCircuit = gate.r1cs().csc_lincheck_circuit();
    let gate = &gate;
    let slot = |rows: &'_ Vec<Box<[F128]>>| {
        let rows = rows.clone();
        vec![UnionSlotProverInput::in_place(
            move |dst| gate.pack_into(&rows, dst),
            gate.r1cs().csc_lincheck_circuit(),
        )]
    };

    assert!(rounds == 32 && log_inv_rate == 1);
    let mut runs = Vec::new();
    let mut samples = Vec::new();
    let toml = flock_prover::pcs::ligerito::embedded_security_config(pcs.m,profile).unwrap();
    let threads = rayon::current_num_threads();
    let (mut verify, mut bytes) = (Vec::new(), 0);
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        let slots = slot(&inputs[run]);
        let mut ch = FsChallenger::new(b"flock-boolean");
        let start = Instant::now();
        if ag {
            let (proof, commitment, _) = prove_fast_ligerito_union_ag(&union, &pcs, slots, &mut ch);
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let mut ch = FsChallenger::new(b"flock-boolean");
            let start = Instant::now();
            verify_ligerito_union_ag(&union, &[lincheck], &commitment, &proof, &pcs, &mut ch)
                .map_err(|e| format!("verify: {e:?}"))?;
            verify.push(start.elapsed().as_secs_f64() * 1000.);
            bytes = bincode::serialized_size(&(&commitment, &proof))?;
            samples.push(ms);
            let pcs_bytes = bincode::serialized_size(&proof.pcs_open)?;
            let input_hash = r1cs_comparison::digest(inputs[run].iter().map(|row|row[0].lo));
            runs.push(json!({"run":run,"input_hash":input_hash,"verified":true,"prove_ms":ms,
                "verify_ms":verify.last().unwrap(),"proof_bytes":bytes,"pcs_bytes":pcs_bytes,
                "other_bytes":bytes-pcs_bytes}));
        } else {
            let (proof, commitment, _) = prove_fast_ligerito_union(&union, &pcs, slots, &mut ch);
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let mut ch = FsChallenger::new(b"flock-boolean");
            let start = Instant::now();
            verify_ligerito_union(&union, &[lincheck], &commitment, &proof, &pcs, &mut ch)
                .map_err(|e| format!("verify: {e:?}"))?;
            if run == 0 {
                eprintln!(
                    "SIZES commitment {} zerocheck {} lincheck {} opening {}",
                    bincode::serialized_size(&commitment)?,
                    bincode::serialized_size(&proof.zerocheck)?,
                    bincode::serialized_size(&proof.lincheck)?,
                    bincode::serialized_size(&proof.pcs_open)?
                );
            }
            verify.push(start.elapsed().as_secs_f64() * 1000.);
            bytes = bincode::serialized_size(&(&commitment, &proof))?;
            samples.push(ms);
            let pcs_bytes = bincode::serialized_size(&proof.pcs_open)?;
            let input_hash = r1cs_comparison::digest(inputs[run].iter().map(|row|row[0].lo));
            runs.push(json!({"run":run,"input_hash":input_hash,"verified":true,"prove_ms":ms,
                "verify_ms":verify.last().unwrap(),"proof_bytes":bytes,"pcs_bytes":pcs_bytes,
                "other_bytes":bytes-pcs_bytes}));
        }
    }
    let median = |v: &mut Vec<f64>| {
        v.remove(0);
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!(
        "{}",
        json!({
            "runs":runs, "threads":threads, "embedded_toml":toml, "pcs_params":pcs,
            "committed_bits": pcs.num_lanes.unwrap() * (1usize << (pcs.m-log_batch_size)),
            "backend": if ag { "flock-ag" } else { "flock-rs" },
            "instances": count, "log_inv_rate": log_inv_rate, "and_gates": products,
            "block_log": gate.k_log(), "rows_log": nu, "address_bits": registry.m_total(),
            "committed_bits_log": union.dense_m(), "log_batch_size": log_batch_size,
            "prove_ms": median(&mut samples), "verify_ms": median(&mut verify), "proof_bytes": bytes,
        })
    );
    Ok(())
}
