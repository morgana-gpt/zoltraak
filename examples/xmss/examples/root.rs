//! Benchmark one fixed root over sixteen independently proved XMSS batches.
//! The optional signer file has the same format as the XMSS benchmark.
//! Arguments are rows per child, workers, signer file (or - for fixtures),
//! paired repetitions, and child log inverse rate. Proof bytes count the
//! transcript only. Public inputs and the header are separate.
//! cargo run --release --features xmss-root --example root -- 2 24 - 3 1
use rcs::{
    Result,
    programs::xmss_root::{CHILD_LOG_INV_RATE, FAN_IN, NodeProof, XmssRoot},
    protocol::pack_wg2,
};
use std::time::{Duration, Instant};

#[path = "../../common/fold.rs"]
mod fold;

// Match page retention and huge-page settings of the recursive benchmark.
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

fn median(v: &mut [Duration]) -> Duration {
    v.sort_unstable();
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let n: usize = args
        .next()
        .map_or(2, |v| v.parse().expect("signatures per proof"));
    let threads = args.next().map_or(1, |v| v.parse().expect("worker count"));
    let file = args.next();
    let repeats = args.next().map_or(3, |v| v.parse().expect("root samples"));
    let rate = args.next().map_or(CHILD_LOG_INV_RATE, |v| {
        v.parse().expect("child log inverse rate")
    });
    assert!(n > 0 && threads > 0 && repeats > 0);
    parallel::set_num_threads(threads);
    let mut inputs = match file.as_deref() {
        None | Some("-") => xmss::fixture::batch_from(0, n * FAN_IN),
        Some(path) => {
            xmss::fixture::signers(std::path::Path::new(path)).expect("verified signer file")
        }
    };
    assert!(inputs.len() >= n * FAN_IN, "insufficient signer records");
    // Use the same ordering as the recursive aggregation benchmark.
    for group in inputs[..n * FAN_IN].chunks_exact_mut(n) {
        group.sort_by_key(|(c, _)| {
            (
                lean_xmss::LeanXmssPublicKey::from_bytes(&c.public_key),
                c.message,
            )
        });
    }
    let start = Instant::now();
    let app = XmssRoot::with_child_rate(xmss::protocol(Default::default())?, rate)?;
    let key = app.inner_key();
    println!(
        "Setup {:?} for {FAN_IN} × {n} on {threads} workers, rate 1/{}",
        start.elapsed(),
        1 << rate
    );
    let groups = inputs[..n * FAN_IN]
        .chunks_exact(n)
        .map(|g| g.iter().map(|x| x.0.words()).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let public: [_; FAN_IN] = groups
        .iter()
        .map(Vec::as_slice)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let mut generator = xmss::WitnessGenerator::default();
    let mut prove_leaf = |i: usize| -> Result<(NodeProof, Duration)> {
        let chunk = &inputs[i * n..(i + 1) * n];
        let start = Instant::now();
        let w = generator.generate(chunk, threads);
        let mut statement = xmss::statement(
            chunk.iter().map(|x| x.0.clone()),
            w.components.map(|c| c.count as u32).to_vec(),
        );
        statement.log_inv_rate = rate as u32;
        let (header, words) = pack_wg2(key.program(), &w.components, &w.images.witness)?;
        let proof = key.prove_wg2(&statement, &header, words, xmss::images(w))?;
        let elapsed = start.elapsed();
        key.verify(&statement, &header, &proof)?;
        Ok((
            NodeProof {
                statement,
                header,
                proof,
            },
            elapsed,
        ))
    };

    // Stage fifteen children. Trial zero warms the prover and is excluded
    // from the medians. Always re-prove the first leaf inside each trial.
    let mut leaves = Vec::with_capacity(FAN_IN);
    for i in 1..FAN_IN {
        leaves.push(prove_leaf(i)?.0);
    }
    let (first, warm) = prove_leaf(0)?;
    leaves.insert(0, first);
    let mut leaves: [_; FAN_IN] = leaves.try_into().ok().unwrap();
    let mut samples: [Vec<Duration>; 4] = std::array::from_fn(|_| vec![]);
    for sample in 0..=repeats {
        let leaf = if sample == 0 {
            warm
        } else {
            let (first, t) = prove_leaf(0)?;
            leaves[0] = first;
            t
        };
        let start = Instant::now();
        let proof = app.prove(&leaves)?;
        let root = start.elapsed();
        let start = Instant::now();
        app.verify(public, &proof)?;
        let elapsed = start.elapsed();
        if sample > 0 {
            for (v, t) in samples.iter_mut().zip([leaf, root, leaf + root, elapsed]) {
                v.push(t);
            }
        }
        if sample == 0 {
            if std::env::var_os("RECURSION_STATS").is_some() {
                for (label, protocol, counts) in [
                    ("XMSS leaf", key, &leaves[0].statement.counts),
                    ("Fixed root", app.root_key(), &proof.counts),
                ] {
                    eprint!("{label} program\n{}", protocol.program_stats()?);
                    eprint!("{label} calls\n{}", protocol.execution_stats(counts)?);
                }
                fold::measure(key, leaves.iter(), &proof.inner)?;
            }
            // Every root source tile addresses bits, including field limbs.
            let words: u64 = proof
                .header
                .tiles
                .iter()
                .map(|t| 1u64 << (t.instance_bits + t.local.free_bits - 6))
                .sum();
            let k = app
                .root_key()
                .program()
                .components
                .iter()
                .position(|c| c.is_keccak())
                .unwrap();
            println!(
                "Leaf {} bytes log {}, root {} bytes log {}, {words} packed words, {} Keccak calls, {} tiles",
                leaves[0].proof.len(),
                leaves[0].header.word_bits,
                proof.proof.len(),
                proof.header.word_bits,
                proof.counts[k],
                proof.header.tiles.len()
            );
        }
        println!(
            "Trial {sample}, leaf {leaf:?}, root {root:?}, sum {:?}, verify {elapsed:?}",
            leaf + root
        );
    }
    let [leaf, root, pair, verify] = samples.each_mut().map(|v| median(v));
    println!(
        "Medians for one leaf {leaf:?}, root {root:?}, paired {pair:?}, final verify {verify:?}"
    );
    Ok(())
}
