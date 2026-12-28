//! Reuse witness buffers and report each RS64 proof after verification.
//! Trial zero warms the process.
use rcs::{
    Result, Verifier,
    verifier::{Profile, pack_wg2},
};
use std::time::Instant;
use xmss::{Input, WitnessGenerator, fixture, statement, verifier};

fn run(
    key: &Verifier,
    generator: &mut WitnessGenerator,
    inputs: &[Input],
    threads: usize,
    trial: usize,
) -> Result<()> {
    let start = Instant::now();
    let p = key.program();
    let w = generator.generate(inputs, threads);
    let counts = w.components.map(|c| u32::try_from(c.count).unwrap());
    let st = statement(inputs.iter().map(|(c, _)| c.clone()), counts.to_vec());
    let generated = Instant::now();
    let (h, words) = pack_wg2(p, &w.components, &w.images.witness)?;
    let packed = Instant::now();
    assert_eq!(
        st.counts[rcs::programs::ranges::PERM] as usize,
        100 * inputs.len()
    );
    let len = words.len();
    let proof = key.prove_wg2(&st, &h, words, xmss::images(w))?;
    let proved = Instant::now();
    let tensor = key.verify_core(&st, &h, &proof)?;
    let reduced = Instant::now();
    key.decide_fresh(&tensor)?;
    let verified = Instant::now();
    let ms = |end: Instant, begin| end.duration_since(begin).as_secs_f64() * 1000.;
    println!(
        "xmss,{:?},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
        p.profile.boolean,
        inputs.len(),
        threads,
        trial,
        len,
        h.tiles.len(),
        p.tensor.len(),
        st.counts.iter().sum::<u32>(),
        proof.len(),
        ms(generated, start),
        ms(packed, generated),
        ms(proved, packed),
        ms(proved, start),
        ms(verified, proved),
        ms(verified, reduced)
    );
    Ok(())
}

fn main() -> Result<()> {
    #[cfg(feature = "tracing-subscriber")]
    if std::env::var_os("XMSS_TRACE").is_some() {
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .init();
    }
    let mut args = std::env::args().skip(1);
    let mut next = |default: usize| {
        args.next()
            .map_or(default, |x| x.parse().expect("expected a positive integer"))
    };
    let (n, threads, trials) = (next(8), next(4), next(3));
    let file = args.next();
    assert!(
        args.next().is_none() && n > 0 && threads > 0 && trials > 0,
        "xmss [signatures] [threads] [trials] [signers.bin]"
    );
    let signers = file.map(|path| fixture::signers(path.as_ref()).expect("read signer file"));
    if let Some(rows) = &signers {
        assert!(
            rows.len() / n > trials,
            "need one batch per trial plus warmup"
        );
    }
    parallel::set_num_threads(threads);
    let key = verifier(Profile::default())?;
    let mut generator = WitnessGenerator::default();
    println!(
        "dsl,backend,signatures,threads,trial,words,tiles,entries,instances,proof_bytes,witness_ms,pack_ms,prove_ms,total_ms,verify_ms,tensor_ms"
    );
    for trial in 0..=trials {
        // Change the public roots between trials so repeated proofs do not
        // all pay exactly the same transcript-dependent grinding cost.
        let fixture;
        let inputs = if let Some(rows) = &signers {
            &rows[trial * n..(trial + 1) * n]
        } else {
            fixture = fixture::batch_from(1 + trial * n, n);
            &fixture[..]
        };
        run(&key, &mut generator, inputs, threads, trial)?;
    }
    Ok(())
}
