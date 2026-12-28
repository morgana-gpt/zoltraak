//! Compare prepared keys on a genuine XMSS execution and its child fold.
//! cargo run --manifest-path examples/xmss/Cargo.toml --release --example matrix -- 1
//! The optional argument is the thread count. Product times start with
//! restricted equality vectors. Folding includes the cost of constructing them.
use rcs::{
    E, Result, Verifier,
    transcript::eq_kernel,
    verifier::{F128, FoldChild, pack_wg2},
};
use std::{hint::black_box, time::Instant};

fn time<T>(samples: usize, mut run: impl FnMut() -> Result<T>) -> Result<f64> {
    let mut times = Vec::new();
    for i in 0..samples + 2 {
        let start = Instant::now();
        let v = run()?;
        let elapsed = start.elapsed();
        black_box(v);
        if i >= 2 {
            times.push(elapsed);
        }
    }
    times.sort_unstable();
    Ok(times[samples / 2].as_secs_f64() * 1e6)
}

fn restrict(point: &[E], indices: &[u128]) -> Vec<F128> {
    let table = eq_kernel(point);
    indices
        .iter()
        .map(|&i| {
            let v = table[usize::try_from(i).unwrap()];
            F128::new(v.c0, v.c1)
        })
        .collect()
}

fn main() -> Result<()> {
    let threads = std::env::args()
        .nth(1)
        .map_or(1, |v| v.parse().expect("thread count"));
    assert!(threads > 0);
    parallel::set_num_threads(threads);
    let dag = xmss::verifier(Default::default())?;
    let naive = Verifier::naive(dag.program().clone())?;
    assert_ne!(dag.program_id(), naive.program_id());
    let input = xmss::fixture::known_answer();
    let w = xmss::witness(std::slice::from_ref(&input), threads);
    let st = xmss::statement([input.0], w.components.map(|c| c.count as u32).to_vec());
    let (h, words) = pack_wg2(dag.program(), &w.components, &w.images.witness)?;
    let prove = |v: &Verifier| v.prove_wg2(&st, &h, words.clone(), xmss::images(&w));
    let prepare = |key: &Verifier| -> Result<_> {
        let proof = prove(key)?;
        key.verify(&st, &h, &proof)?;
        let children = [FoldChild {
            inherited: key.empty_matrix_pair()?,
            fresh: key.child_obligations(&st, &h, &proof)?,
        }];
        let fold = key.prove_child_fold(&children)?;
        let pair = key.fold_children(&children, &fold)?;
        key.decide_pair(&pair)?;
        Ok((proof, children, pair))
    };
    let dag_case = prepare(&dag)?;
    let naive_case = prepare(&naive)?;
    let pair = &dag_case.2;
    assert_eq!(naive.matrix().eval(&pair.tensor.point)?, pair.tensor.value);
    let (row, col) = pair
        .tensor
        .point
        .split_at(3 + usize::from(dag.program().output_bits));
    let (rows, cols) = dag.matrix().support();
    assert!(naive.matrix().support() == (rows, cols));
    let x = restrict(col, cols);
    let y = restrict(row, rows);
    assert!(dag.matrix().forward(&x) == naive.matrix().forward(&x));
    assert!(dag.matrix().backward(&y) == naive.matrix().backward(&y));
    println!(
        "{} live rows, {} live columns. {threads} thread(s). Medians in us, setup excluded.",
        rows.len(),
        cols.len()
    );
    println!("key\tforward\tbackward\tpoint\tfresh\tverify\tfold\tprove");
    for (name, key, (proof, children, pair)) in
        [("naive", &naive, &naive_case), ("vspark", &dag, &dag_case)]
    {
        let fwd = time(51, || Ok(key.matrix().forward(black_box(&x))))?;
        let bwd = time(51, || Ok(key.matrix().backward(black_box(&y))))?;
        let point = time(21, || key.decide_accumulator(&pair.tensor))?;
        let fresh = time(21, || key.decide_fresh(&children[0].fresh.tensor))?;
        let verify = time(11, || key.verify(&st, &h, proof))?;
        let fold = time(21, || key.prove_child_fold(children))?;
        let prove = time(11, || prove(key))?;
        println!(
            "{name}\t{fwd:.1}\t{bwd:.1}\t{point:.1}\t{fresh:.1}\t{verify:.1}\t{fold:.1}\t{prove:.1}"
        );
    }
    Ok(())
}
