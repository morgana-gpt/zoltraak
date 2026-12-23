//! Isolate the R1CS backend from Keccak on the same Boolean mixer and inputs.
#[path = "support/boolean.rs"]
mod boolean;
use rcs::{
    Program, Statement, Verifier,
    verifier::{self, BooleanBackend, Profile, pack_frames},
};
use std::time::Instant;

fn main() -> rcs::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut next = |default: usize| {
        args.next()
            .map_or(default, |x| x.parse().expect("unsigned argument"))
    };
    let (n, rounds, threads, trials) = (next(16384), next(16), next(8), next(5));
    assert!(
        args.next().is_none()
            && n > 0
            && n <= u32::MAX as usize
            && rounds > 0
            && threads > 0
            && trials > 0
    );
    parallel::set_num_threads(threads);
    let source = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![boolean::entry(), boolean::mixer(rounds, false, false)],
    };
    let mut keys = [BooleanBackend::Rs64Component, BooleanBackend::Rmfe16].map(|boolean| {
        let p = verifier::Program::from_rcs(
            &source,
            Profile {
                boolean,
                ..Default::default()
            },
        )
        .unwrap();
        Verifier::naive(p).unwrap()
    });
    println!("backend,instances,rounds,threads,trial,pack_ms,prove_ms,total_ms,verify_ms");
    for trial in 0..=trials {
        let cell = |i: usize| (i as u64 + trial as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let frames = [
            vec![vec![0]],
            (0..n)
                .map(|i| boolean::frame(rounds, i, cell(i), false))
                .collect(),
        ];
        let mut left = vec![vec![0, 0]];
        left.extend((0..n).map(|i| vec![2, i as u64, cell(i)]));
        let st = Statement {
            counts: vec![1, n as u32],
            left,
            right: vec![],
            log_inv_rate: 1,
        };
        for key in &keys {
            let start = Instant::now();
            let (h, words) = pack_frames(key.program(), &frames)?;
            let packed = Instant::now();
            let proof = key.prove_owned(&st, &h, words)?;
            let proved = Instant::now();
            key.verify(&st, &h, &proof)?;
            let ms = |a: Instant, b| a.duration_since(b).as_secs_f64() * 1000.;
            println!(
                "{:?},{n},{rounds},{threads},{trial},{:.3},{:.3},{:.3},{:.3}",
                key.program().profile.boolean,
                ms(packed, start),
                ms(proved, packed),
                ms(proved, start),
                ms(Instant::now(), proved)
            );
        }
        keys.reverse();
    }
    Ok(())
}
