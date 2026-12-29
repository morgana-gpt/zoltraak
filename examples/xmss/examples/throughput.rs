//! Verify two independent XMSS proofs in sequence or with both in flight.
//! Both callers share the worker pool. Keys and writable scratch stay private.
use rcs::{Proof, Result, Verifier, verifier::pack_wg2};
use std::{thread, time::Instant};
use xmss::{Input, WitnessGenerator, fixture, statement, verifier};

struct Prover {
    key: Verifier,
    witness: WitnessGenerator,
}

impl Prover {
    fn new() -> Result<Self> {
        Ok(Self {
            key: verifier(Default::default())?,
            witness: WitnessGenerator::default(),
        })
    }

    fn prove(&mut self, inputs: &[Input], threads: usize) -> Result<Proof> {
        let w = self.witness.generate(inputs, threads);
        let counts = w.components.map(|c| u32::try_from(c.count).unwrap());
        let st = statement(inputs.iter().map(|(c, _)| c.clone()), counts.to_vec());
        let (header, words) = pack_wg2(self.key.program(), &w.components, &w.images.witness)?;
        let proof = self.key.prove_wg2(&st, &header, words, xmss::images(w))?;
        self.key.verify(&st, &header, &proof)?;
        Ok(proof)
    }
}

fn pair(
    provers: &mut [Prover; 2],
    inputs: &[Input],
    threads: usize,
    concurrent: bool,
) -> Result<[Proof; 2]> {
    let [a, b] = provers;
    let (left, right) = inputs.split_at(inputs.len() / 2);
    if !concurrent {
        return Ok([a.prove(left, threads)?, b.prove(right, threads)?]);
    }
    // Start both calls outside the parallel pool. A nested dispatch from
    // a worker can deadlock while the same pool is processing its caller.
    thread::scope(|scope| {
        let first = thread::Builder::new()
            .stack_size(8 << 20)
            .spawn_scoped(scope, || a.prove(left, threads))
            .expect("start second prover");
        let second = b.prove(right, threads);
        Ok([first.join().expect("first prover panicked")?, second?])
    })
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let concurrent = match args.next().as_deref() {
        Some("paired") => true,
        Some("serial") => false,
        _ => panic!(
            "throughput serial|paired [signatures per proof] [workers] [trials] [signers.bin]"
        ),
    };
    let mut next = |default: usize| {
        args.next()
            .map_or(default, |x| x.parse().expect("expected a positive integer"))
    };
    let (n, threads, trials) = (next(8), next(4), next(3));
    let count = n.checked_mul(2).expect("batch too large");
    let file = args.next();
    assert!(args.next().is_none() && n > 0 && threads > 0 && trials > 0);
    assert!(trials < usize::MAX / count);
    let signers = file.map(|path| fixture::signers(path.as_ref()).expect("read signer file"));
    if let Some(rows) = &signers {
        assert!(
            rows.len() / count > trials,
            "need two batches per trial plus warmup"
        );
    }

    parallel::set_num_threads(threads);
    parallel::init();
    let mut provers = [Prover::new()?, Prover::new()?];
    println!("mode,signatures_per_proof,workers,trial,pair_ms,signatures_per_second");
    for trial in 0..=trials {
        let start = trial * count;
        let generated;
        let inputs = if let Some(rows) = &signers {
            &rows[start..start + count]
        } else {
            generated = fixture::batch_from(1 + start, count);
            &generated[..]
        };
        let now = Instant::now();
        let _proofs = pair(&mut provers, inputs, threads, concurrent)?;
        let seconds = now.elapsed().as_secs_f64();
        let mode = if concurrent { "paired" } else { "serial" };
        println!(
            "{mode},{n},{threads},{trial},{:.3},{:.2}",
            seconds * 1000.,
            count as f64 / seconds
        );
    }
    Ok(())
}

#[test]
fn concurrent_proofs_match_serial_in_input_order() {
    let inputs = fixture::batch_from(1, 4);
    let mut provers = [Prover::new().unwrap(), Prover::new().unwrap()];
    let serial = pair(&mut provers, &inputs, 2, false).unwrap();
    let paired = pair(&mut provers, &inputs, 2, true).unwrap();
    assert!(serial == paired);
}
