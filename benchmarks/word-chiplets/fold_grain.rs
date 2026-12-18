//! Compare the actual published nested/row-grain folds with the bounded-job source.
//! A runner extracts exact source functions, preserving their bodies and hashes.
mod kernels {
    include!(env!("FOLD_CHECK_SOURCE"));
}
use primitives::field::F128;
use serde_json::json;
use std::alloc::System;
#[global_allocator]
static ALLOCATOR: System = System;
fn rng(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn check(count: usize, chunk: usize, salt: u64, kind: usize) {
    let mut seed = 0x549a67509e21889a ^ salt;
    let words: Vec<[Vec<u64>; 3]> = (0..count.div_ceil(chunk))
        .map(|row| {
            let live = (count - row * chunk).min(chunk);
            std::array::from_fn(|operand| {
                let n = match kind {
                    1 if operand == 1 => live / 2,
                    2 => live / 2,
                    3 => 0,
                    4 => live + 3,
                    _ => live,
                };
                (0..n).map(|_| rng(&mut seed)).collect()
            })
        })
        .collect();
    let rows: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(row, w)| kernels::Operands {
            component: 0,
            row,
            words: w.each_ref().map(Vec::as_slice),
        })
        .collect();
    let mu: Vec<_> = (0..64)
        .map(|_| F128::new(rng(&mut seed), rng(&mut seed)))
        .collect();
    let nested: Vec<_> = kernels::fold(&rows, &mu)
        .into_iter()
        .enumerate()
        .flat_map(|(index, mut row)| {
            let live = (count - index * chunk).min(chunk);
            row.resize(live, [F128::ZERO; 3]);
            row.truncate(live);
            row
        })
        .collect();
    let record = kernels::fold_flat_record(&rows, &mu, chunk, count);
    let row = kernels::fold_flat(&rows, &mu, chunk, count);
    assert_eq!(nested.len(), count);
    assert_eq!(
        nested, record,
        "published nested vs record fold: count={count} chunk={chunk}"
    );
    assert_eq!(
        nested, row,
        "published nested vs row fold: count={count} chunk={chunk}"
    );
}
fn main() {
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut cases = 0;
    for chunk in [1usize, 2, 4, 16, 64, 128, 256, 4096, 16384, 32768] {
        for count in [
            0usize, 1, 2, 3, 7, 15, 31, 63, 64, 65, 127, 128, 129, 257, 4095, 4096, 4097, 16383,
            16384, 16385, 32767, 32768, 32769,
        ] {
            for kind in 0..5 {
                check(count, chunk, cases as u64, kind);
                cases += 1;
            }
        }
    }
    for count in [65535usize, 65536, 65537, 1 << 20] {
        check(count, 128, cases as u64, 0);
        cases += 1;
    }
    println!(
        "{}",
        json!({"exact_fold_cases":cases,"implementations":3,
        "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads()})
    );
}
