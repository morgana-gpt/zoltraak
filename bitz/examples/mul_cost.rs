//! Time the same padded reduction used by the tiled prover, without building an EVM key.
use std::time::Instant;
use zoltraak_bitz::{Workspace, mul};

fn fill_products(words: &mut [u64], live: usize, dense: bool) {
    let padded = words.len() / 16;
    // (2^256 - 1) * x = (x - 1) * 2^256 + (2^256 - x).
    for i in 0..live {
        let x = (i as u64).wrapping_mul(0x9e3779b97f4a7c15) | 1;
        for lane in [0, 1, 2, 3, 9, 10, 11] {
            words[lane * padded + i] = u64::MAX;
        }
        words[4 * padded + i] = x;
        words[8 * padded + i] = x.wrapping_neg();
        words[12 * padded + i] = x - 1;
        if dense {
            // Set x's upper 192 bits too. The nonzero low word stops
            // carry propagation in both x - 1 and 2^256 - x.
            for j in 1..4 {
                words[(4 + j) * padded + i] = u64::MAX;
                words[(8 + j) * padded + i] = 0;
                words[(12 + j) * padded + i] = u64::MAX;
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let reuse = args.next_if(|x| x == "--reuse").is_some();
    let mode = args.next_if(|x| x == "--dense" || x == "--zero");
    let trials: usize = args
        .next()
        .expect("mul_cost [--reuse] [--dense|--zero] TRIALS LIVE...")
        .parse()
        .unwrap();
    assert!(trials > 0 && args.len() > 0);
    println!("live,padded,trial,threads,prove_ms,verify_ms,proof_bytes,scratch_bytes,release_ms");
    let mut ws = Workspace::default();
    for arg in args {
        let live: usize = arg.parse().unwrap();
        assert!(live > 0);
        let padded = live.next_power_of_two();
        let mut words = vec![0; padded * 16];
        if mode.as_deref() != Some("--zero") {
            fill_products(&mut words, live, mode.as_deref() == Some("--dense"));
        }
        for trial in 0..trials {
            // Trial zero includes growth when reusing a smaller workspace.
            // The same trial always has the same seed in both modes.
            let mut seed = [0u8; 32];
            seed[..8].copy_from_slice(&(trial as u64).to_le_bytes());
            let start = Instant::now();
            let (proof, query) = mul::prove_padded(&mut ws, &seed, &words, live).unwrap();
            let prove_ms = start.elapsed().as_secs_f64() * 1e3;
            let scratch = ws.scratch_bytes();
            let release_ms = if reuse {
                0.0
            } else {
                let start = Instant::now();
                drop(std::mem::take(&mut ws));
                start.elapsed().as_secs_f64() * 1e3
            };
            let start = Instant::now();
            assert_eq!(
                mul::verify(&seed, padded.ilog2() as usize, &proof),
                Some(query)
            );
            let verify_ms = start.elapsed().as_secs_f64() * 1e3;
            let bytes = proof.narg_string.len() + proof.hints.len();
            println!(
                "{live},{padded},{trial},{},{prove_ms:.3},{verify_ms:.3},{bytes},{scratch},{release_ms:.3}",
                rayon::current_num_threads()
            );
        }
    }
}
