mod protocol;
mod rows;
use protocol::{Input, Setup, ms};
use serde_json::json;
use std::time::Instant;

fn fixture(n: usize, mut seed: u64) -> Input {
    let mut next = || {
        seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    };
    let mut perm: Vec<u32> = (0..1 << n).collect();
    let a: Vec<_> = perm.iter().map(|_| next()).collect();
    for i in (1..perm.len()).rev() {
        let j = ((next() as u128 * (i + 1) as u128) >> 64) as usize;
        perm.swap(i, j);
    }
    let b = perm.iter().map(|&j| a[j as usize]).collect();
    Input { a, b, perm }
}

fn sample<const D: usize>(input: &Input, n: usize, fp: usize) -> serde_json::Value {
    let setup = Setup::<D>::new(n, fp);
    let (proof, r, y, t) = setup.prove(input);
    let start = Instant::now();
    assert!(setup.verify(&proof, &r, y));
    let verify = ms(start);
    // Independent oracle, separate from the split-equality implementation.
    let literal = input
        .b
        .iter()
        .map(|&v| om_field::K::from_u128(v.into()))
        .collect::<Vec<_>>();
    assert_eq!(om_sumcheck::mle_eval(&literal, &r), y);
    let bits = if fp == 0 { setup.bits.to_vec() } else { vec![] };
    json!({"chunks":bits,"fingerprints":fp,"proof_bytes":proof.bytes(),"allocated_bits_per_row":1usize<<(setup.layout.ell-n),
        "pack":t.pack,"commit":t.commit,"read_or_gp":t.reduction,"rows":t.rows,"mosaic":t.mosaic,"open":t.open,
        "total":t.total,"verify":verify})
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(args.len(), 5, "log_n threads warmups repeats seed");
    let n: usize = args[0].parse().unwrap();
    let threads: usize = args[1].parse().unwrap();
    let warmups: usize = args[2].parse().unwrap();
    let repeats: usize = args[3].parse().unwrap();
    let seed: u64 = args[4].parse().unwrap();
    assert!((12..=20).contains(&n) && threads > 0 && repeats > 0);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .unwrap();
    let input = fixture(n, seed);
    // Include the reference 4-bit chunk width and alternatives around
    // the 128-bit allocation boundary. Rotate first position across runs.
    let mut cases = vec![0, 1];
    let d = n.div_ceil(4);
    cases.extend(d..=d + 1);
    if n >= 17 {
        cases.push(d + 2);
    }
    for i in 0..warmups + repeats {
        for &case in &cases {
            let mut row = match case {
                0 | 1 => sample::<4>(&input, n, case + 1),
                3 => sample::<3>(&input, n, 0),
                4 => sample::<4>(&input, n, 0),
                5 => sample::<5>(&input, n, 0),
                6 => sample::<6>(&input, n, 0),
                7 => sample::<7>(&input, n, 0),
                _ => unreachable!(),
            };
            if i >= warmups {
                row["log_n"] = json!(n);
                row["seed"] = json!(seed);
                row["threads"] = json!(threads);
                row["repeat"] = json!(i - warmups);
                println!("{row}");
            }
        }
        cases.rotate_left(1);
    }
}
