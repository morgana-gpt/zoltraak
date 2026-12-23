//! Measurement and word-aligned image validation, independent of program state.
use std::{hint::black_box as bb, time::Instant};
use witness::FrozenRecords;
pub type Trace<const WORDS: usize> = (FrozenRecords, [u64; WORDS]);
fn rows(w: &writer::Witness) -> [Vec<Vec<u64>>; 2] {
    let mut rows = [Vec::new(), Vec::new()];
    for (id, c) in w.components.iter().enumerate() {
        for side in 0..2 {
            let widths = writer::TUPLE_BITS[id][side];
            for instance in 0..c.count {
                let bits = w.permutation_instance(id, instance, side);
                let mut offset = 0;
                for &width in widths {
                    assert_eq!(width % 64, 0);
                    rows[side].push(bits[offset / 64..(offset + width) / 64].to_vec());
                    offset += width;
                }
            }
        }
    }
    for side in &mut rows {
        side.sort();
    }
    rows
}
pub fn validate<const WORDS: usize>(
    inputs: [u64; WORDS],
    native: fn([u64; WORDS]) -> Trace<WORDS>,
    generated: fn([u64; WORDS]) -> Trace<WORDS>,
    threads: usize,
) {
    for seed in [inputs, [0; WORDS], [u64::MAX; WORDS]] {
        let trace = generated(seed);
        let expected = native(seed);
        assert_eq!(trace.1, expected.1);
        assert_eq!(*trace.0, *expected.0);
        let prepared = writer::allocate(&trace.0, threads, &writer::BalancedStaticScheduler);
        #[cfg(feature = "no-alloc")]
        let w = crate::no_alloc::check(|| writer::write(prepared));
        #[cfg(not(feature = "no-alloc"))]
        let w = writer::write(prepared);
        let [left, right] = rows(&w);
        assert_eq!(left, right);
        assert_eq!(
            w.components.iter().map(|c| c.count).sum::<usize>(),
            trace.0.len()
        );
    }
}

pub fn run<const WORDS: usize>(
    inputs: [u64; WORDS],
    rounds: usize,
    native: fn([u64; WORDS]) -> Trace<WORDS>,
    generated: fn([u64; WORDS]) -> Trace<WORDS>,
    threads: usize,
) {
    validate(inputs, native, generated, threads);
    let iterations = (1_000_000 / (rounds * WORDS)).clamp(512, 16384);
    println!("n,m,sample,native_ns,wg1_ns");
    for j in 0..14 {
        let measure = |f: fn([u64; WORDS]) -> Trace<WORDS>| {
            let start = Instant::now();
            for _ in 0..iterations {
                bb(f(bb(inputs)));
            }
            start.elapsed().as_secs_f64() * 1e9 / iterations as f64
        };
        let (a, b) = if j % 2 == 0 {
            (measure(native), measure(generated))
        } else {
            let b = measure(generated);
            (measure(native), b)
        };
        if j >= 4 {
            println!("{rounds},{WORDS},{},{a},{b}", j - 4);
        }
    }
}
