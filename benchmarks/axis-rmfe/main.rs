//! Standalone, checked three-way nonlinear reduction experiments.
#[cfg(feature = "audit-jemalloc")]
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
use rcs::{
    description::{AffineBit, Layer},
    verifier::axis_bench,
};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};
fn mix(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
    v ^ (v >> 31)
}
fn dense(rows: usize, n: usize) -> (Layer, Vec<Vec<u64>>) {
    let layer = Layer {
        left: (0..rows).map(|r| AffineBit::wire(r as u32)).collect(),
        right: (0..rows)
            .map(|r| AffineBit::wire(((r + 1) % rows) as u32))
            .collect(),
        add: (0..rows)
            .map(|r| AffineBit::wire((rows + r) as u32))
            .collect(),
    };
    let frames = parallel::map_collect(n, |i| {
        let mut w = vec![0u64; 2 * rows / 64];
        for j in 0..rows / 64 {
            w[j] = mix(0x7a6f6c747261616b
                ^ (i as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ (j as u64).wrapping_mul(0xd1b54a32d192ed03));
        }
        for j in 0..rows / 64 {
            w[rows / 64 + j] = w[j] & ((w[j] >> 1) | (w[(j + 1) % (rows / 64)] << 63));
        }
        w
    });
    (layer, frames)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        return Err("OUT COUNTS_CSV ROUNDS [CIRCUITS WITNESS]".into());
    }
    let out = PathBuf::from(&a[0]);
    std::fs::create_dir_all(&out)?;
    let counts: Vec<usize> = a[1].split(',').map(str::parse).collect::<Result<_, _>>()?;
    let rounds: usize = a[2].parse()?;
    assert!(counts.iter().all(|&n| n > 0 && n <= 100000));
    assert!(rounds > 0 && rounds <= 20);
    parallel::set_num_threads(24);
    parallel::init();
    let modes_csv = std::env::var("AXIS_BENCH_MODES")
        .unwrap_or_else(|_| "ordinary-current,ordinary,x,y,y-w".into());
    let modes: Vec<&str> = modes_csv.split(',').collect();
    assert!(!modes.is_empty());
    let mut fixtures: Vec<(String, Layer, Vec<Vec<u64>>)> = vec![];
    if a.len() == 5 {
        let t = Instant::now();
        let raw = std::fs::read_to_string(&a[3])?;
        let (source, names) = rcs::programs::evm::circuit::compile(&raw, 0)?;
        let w: Value = serde_json::from_reader(std::fs::File::open(&a[4])?)?;
        for id in [90usize, 104, 136, 208, 494] {
            let frames: Vec<Vec<u64>> = serde_json::from_value(w["frames"][id].clone())?;
            let layer = source.source.components[id]
                .local_r1cs()
                .ok_or("component has no Boolean relation")?
                .clone();
            fixtures.push((names[id].clone(), layer, frames));
        }
        eprintln!(
            "{}",
            json!({"stage":"fixtures-loaded","ms":t.elapsed().as_secs_f64()*1000.})
        );
    }
    let (l, f) = dense(8192, 1);
    fixtures.push(("cyclic_and_8192".into(), l, f));
    let mut runs = vec![];
    let mut metadata = vec![];
    for (name, layer, corpus) in &fixtures {
        let terms = layer
            .left
            .iter()
            .chain(&layer.right)
            .chain(&layer.add)
            .map(|f| f.terms.len())
            .sum::<usize>();
        metadata.push(json!({"name":name,"rows":layer.left.len(),"witness_words":corpus[0].len(),"corpus_instances":corpus.len(),"affine_terms":terms,"affine_constants":layer.left.iter().chain(&layer.right).chain(&layer.add).filter(|f|f.constant).count()}));
        for &n in &counts {
            // The dense generator exactly matches the previous synthetic benchmark.
            // EVM repetitions retain original complete local frames, including auxiliary wires.
            let frames = if name == "cyclic_and_8192" {
                dense(8192, n).1
            } else {
                (0..n).map(|i| corpus[i % corpus.len()].clone()).collect()
            };
            let check = n * layer.left.len() <= 1_000_000;
            let mut expected = None;
            // One untimed warm-up per fixture/count/orientation.
            for &mode in &modes {
                let r = axis_bench::run(layer, &frames, mode, check);
                if let Some(v) = &expected {
                    assert_eq!(&r["terminal"], v);
                } else {
                    expected = Some(r["terminal"].clone());
                }
            }
            for round in 0..rounds {
                for position in 0..modes.len() {
                    let mode = modes[(position + round) % modes.len()];
                    let mut r = axis_bench::run(layer, &frames, mode, check);
                    assert_eq!(Some(&r["terminal"]), expected.as_ref());
                    r["fixture"] = json!(name);
                    r["round"] = json!(round + 1);
                    runs.push(r);
                }
            }
            eprintln!(
                "{}",
                json!({"stage":"case-complete","fixture":name,"instances":n,"rounds":rounds})
            );
            std::fs::write(out.join("runs.json"), serde_json::to_vec_pretty(&runs)?)?;
        }
    }
    let (bad_layer, mut bad_frames) = dense(64, 3);
    bad_frames[0][1] ^= 1;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut rejected = 0;
    for &mode in &modes {
        let result =
            std::panic::catch_unwind(|| axis_bench::run(&bad_layer, &bad_frames, mode, false));
        assert!(
            result.is_err(),
            "incorrect product must violate a reduction boundary"
        );
        rejected += 1;
    }
    std::panic::set_hook(hook);
    // Basis-level exhaustive verification of the polynomial RMFE is done by the
    // dependency; here every run checks projected products and sumcheck identities.
    let result = json!({"schema":3,"allocator":if cfg!(feature="audit-jemalloc"){"jemalloc"}else{"system"},"modes":modes,"counts":counts,"rounds":rounds,"backend_threads":parallel::num_threads(),"rayon_threads_env":std::env::var("RAYON_NUM_THREADS").ok(),"order":"rs64 and rmfe16: high visits then rows then low normalization; ordinary-current: visits then rows; ordinary: rows then visits","protocol_scope":"isolated arithmetic kernels; fixed challenges; no Fiat-Shamir, commitment, hybrid verifier or EVM proof","fixtures":metadata,"invalid_product_rejections":rejected,"runs":runs});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}
