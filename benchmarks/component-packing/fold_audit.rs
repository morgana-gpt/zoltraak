//! Isolated allocation/scheduling audit; this is not an end-to-end benchmark.
use primitives::field::F128;
use serde_json::json;
use std::{hint::black_box, time::Instant};
const LOW: usize = 6;
include!(env!("COMPONENT_FOLD_SOURCE"));
fn padded_rows(rows: &[Operands], mu: &[F128]) -> Vec<Vec<[F128; 3]>> {
    const STRIDE: usize = 260;
    let mut table = vec![F128::ZERO; 8 * STRIDE];
    for k in 0..8 {
        for v in 1..256usize {
            let bit = v.trailing_zeros() as usize;
            table[k * STRIDE + v] = table[k * STRIDE + (v & (v - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| (0..8).fold(F128::ZERO, |sum, k| sum + table[k * STRIDE + ((word >> (8 * k)) as usize & 255)]);
    parallel::map_collect(rows.len(), |i| {
        let row = &rows[i];
        (0..row.packs()).map(|p| std::array::from_fn(|j| at(row.word(j,p)))).collect()
    })
}
fn vector_columns(rows: &[Operands], mu: &[F128]) -> Vec<Vec<[F128; 3]>> {
    let matrix = primitives::bit_fold::BitFold::new(mu);
    parallel::map_collect(rows.len(), |i| {
        let row = &rows[i];
        let mut out = Vec::with_capacity(row.packs());
        for first in (0..row.packs()).step_by(64) {
            let live = (row.packs() - first).min(64);
            let decoded: [[F128; 64]; 3] = std::array::from_fn(|operand| {
                let words: [u64; 64] = std::array::from_fn(|j| {
                    if j < live { row.word(operand, first + j) } else { 0 }
                });
                let columns = std::array::from_fn::<_, 8, _>(|byte| {
                    std::array::from_fn::<_, 64, _>(|j| (words[j] >> (8 * byte)) as u8)
                });
                let mut values = [F128::ZERO; 64];
                matrix.fold_columns(&columns, &mut values);
                values
            });
            for j in 0..live { out.push(std::array::from_fn(|operand| decoded[operand][j])); }
        }
        out
    })
}
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *seed
}
fn main() {
    parallel::set_num_threads(4);
    parallel::init();
    for (rows, count) in [(4, 65536), (28, 65536), (252, 1024), (1788, 1024)] {
        for entropy in ["random", "binary"] {
            let mut seed = 19;
            let storage: Vec<[Vec<u64>; 3]> = (0..rows).map(|_| std::array::from_fn(|_| {
                (0..count).map(|_| { let x=next(&mut seed); if entropy=="random" { x } else if x&1==0 {0} else {u64::MAX} }).collect()
            })).collect();
            let operands: Vec<_> = storage.iter().enumerate().map(|(row, words)| Operands { component:0, row, words:words.each_ref().map(Vec::as_slice) }).collect();
            let mu:Vec<_>=(0..64).map(|_| F128::new(next(&mut seed),next(&mut seed))).collect();
            let reference=fold(&operands,&mu);
            for block in [256,1024,4096,16384] { assert_eq!(fold_blocked(&operands,&mu,block),reference); }
            assert_eq!(vector_columns(&operands,&mu),reference);
            assert_eq!(padded_rows(&operands,&mu),reference);
            drop(reference);
            let mut timings = vec![Vec::new();7];
            for sample in 0..11 {
                let mut order:Vec<_>=(0..7).collect();if sample%2==1 {order.reverse();}
                for variant in order {
                    let clock=Instant::now();
                    let out=if variant==0 {fold(black_box(&operands),black_box(&mu))} else if variant==5 {vector_columns(black_box(&operands),black_box(&mu))} else if variant==6 {padded_rows(black_box(&operands),black_box(&mu))} else {fold_blocked(black_box(&operands),black_box(&mu),[256,1024,4096,16384][variant-1])};
                    let elapsed=clock.elapsed().as_secs_f64()*1000.;black_box(&out);
                    if sample>=2 {timings[variant].push(elapsed);}
                    drop(out);
                }
            }
            let mut records=Vec::new();
            for (variant,mut times) in timings.into_iter().enumerate() {
                let samples=times.clone();times.sort_by(f64::total_cmp);
                records.push(json!({"variant":if variant==0 {"original-row".to_string()} else if variant==5 {"vector-columns".to_string()} else if variant==6 {"padded-row".to_string()} else {format!("blocked-{}",[256,1024,4096,16384][variant-1])},"samples_ms":samples,"min_ms":times[0],"median_ms":times[4],"max_ms":times[8]}));
            }
            println!("{}",json!({"rows":rows,"words_per_row":count,"entropy":entropy,"output_triples":rows*count,"records":records}));
        }
    }
}
