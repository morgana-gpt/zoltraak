//! Compare the same reduction boundary, before any PCS or RCS work.
use common::{BitZParams, LinearClaim, OpeningQuery, SecurityLevel, Shape};
use field::{F128 as B, FqDefault as F, Q100};
use primitives::field::F128 as E;
use std::{hint::black_box, time::Instant};
use transcript::{build_prover, build_verifier};
use zoltraak_bitz::{Workspace, check};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn throughput<T: Copy + std::ops::Mul<Output = T>>(v: &[T]) -> f64 {
    let t = Instant::now();
    let mut x: [T; 8] = v[..8].try_into().unwrap();
    for _ in 0..32 {
        for block in v.as_chunks::<8>().0 {
            for i in 0..8 {
                x[i] = x[i] * block[i];
            }
        }
        black_box(&mut x);
    }
    black_box(x);
    ms(t)
}
fn main() {
    let args = std::env::args()
        .skip(1)
        .map(|s| s.parse::<usize>().unwrap())
        .collect::<Vec<_>>();
    let [log_bits, log_rows, reps] = args[..] else {
        panic!("log_bits log_rows repeats")
    };
    let shape = Shape::new(log_rows, log_bits - log_rows).unwrap();
    let mut seed = 0x9416a3cd561bb7d9u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut random = || u128::from(next()) | (u128::from(next()) << 64);
    let bits: Vec<_> = (0..1 << shape.log_packed_len()).map(|_| random()).collect();
    let packed: Vec<_> = bits.iter().copied().map(B::from).collect();
    let prover = prover::BitZProver::<F>::new(
        BitZParams::new(shape, field::gf128::smallest_generator()).unwrap(),
        8,
    );
    let table = prover.params().table(&packed).unwrap();
    let weights: Vec<_> = (0..shape.rows()).map(|_| random() % Q100).collect();
    let columns: Vec<_> = (0..shape.columns()).map(|_| F::from(random())).collect();
    let sums = common::fold_columns(&table, &weights);
    let y = sums
        .iter()
        .zip(&columns)
        .map(|(&v, &w)| F::from(v) * w)
        .sum();
    let claim = LinearClaim::new(
        prover.params(),
        weights.iter().copied().map(F::from).collect(),
        columns,
        y,
    )
    .unwrap();
    let original = || {
        let mut ps = build_prover(b"parity", b"bitz");
        let t = Instant::now();
        let fold = prover
            .send_fold(&claim, &table, &mut ps, SecurityLevel::Bits100)
            .unwrap();
        let q = prover::gkr_reduce(&mut ps, &fold, &table, SecurityLevel::Bits100).unwrap();
        let elapsed = ms(t);
        let OpeningQuery::InnerProduct { claim } = q else {
            unreachable!()
        };
        let check: B = claim
            .column_weights()
            .iter()
            .enumerate()
            .map(|(j, &w)| {
                let mut s = B::from(0u64);
                for &x in claim
                    .row_weights()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, x)| table.bit(j, i).then_some(x))
                {
                    s += x;
                }
                s * w
            })
            .sum();
        assert_eq!(check, claim.target());
        black_box(ps.finish());
        elapsed
    };
    let mut scratch = Workspace::default();
    let mut native = || {
        let mut ps = build_prover(b"parity", b"bitz");
        let t = Instant::now();
        let query = scratch.reduce(&mut ps, &bits, &weights);
        let elapsed = ms(t);
        let proof = ps.finish();
        let mut vs = build_verifier(b"parity", b"bitz", &proof);
        assert_eq!(
            check(&mut vs, &weights, shape.columns(), Q100, |s| s == sums).unwrap(),
            query
        );
        vs.check_eof().unwrap();
        let val: E = query
            .column
            .iter()
            .enumerate()
            .map(|(j, &w)| {
                let s: E = query
                    .row
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &x)| table.bit(j, i).then_some(x))
                    .sum();
                s * w
            })
            .sum();
        assert_eq!(val, query.value);
        elapsed
    };
    if std::env::var_os("NATIVE_ONLY").is_some() {
        for _ in 0..reps {
            println!("{}", native());
        }
        return;
    }
    let base = &packed[..4096];
    let tower: Vec<_> = base.iter().map(|x| E::new(x.lo, x.hi)).collect();
    for pass in 0..=reps {
        let (a, b) = if pass % 2 == 0 {
            (original(), native())
        } else {
            let b = native();
            (original(), b)
        };
        let (f, g) = (throughput(base), throughput(&tower));
        if pass > 0 {
            println!(
                "{log_bits},{log_rows},{},{pass},{a:.6},{b:.6},{f:.6},{g:.6}",
                rayon::current_num_threads()
            );
        }
    }
}
