// SPDX-License-Identifier: MIT OR Apache-2.0
//! Commit the complete WG2 Keccak states directly as bit planes. The pinned
//! donor's lane callback would undo the transpose only to repeat it in pack_bits.
use super::{Rows, Tile, keccak, keccak_lane, offset};

// Amortize planning and distribute enough independent row bands.
pub(super) const MIN_ROWS: usize = 1 << 16;
const BAND: usize = 4096;
const ROWS_PER_STATE: usize = donor::witness::BLOCK;
const WORDS_PER_POSITION: usize = ROWS_PER_STATE / 64;
type Position = [u64; WORDS_PER_POSITION];
const _: () = assert!(
    ROWS_PER_STATE == 512
        && BAND.is_power_of_two()
        && BAND >= ROWS_PER_STATE
        && keccak::BITS == 1600
        && keccak::STATES[0] == keccak::OUTPUT
        && keccak::STATES[1] == keccak::INPUT
        && keccak::STATES[2] == keccak::MIDDLE
);

#[derive(Default)]
pub(super) struct Planes<'a>([Vec<(usize, &'a mut [u64])>; 32]);

impl<'a> Planes<'a> {
    // The caller already split out disjoint tiles for the ordinary packer.
    // Subdivide those same slices instead of constructing a second layout.
    pub(super) fn push(&mut self, t: &Tile, dst: &'a mut [u64]) {
        let lane = keccak_lane(t).expect("complete Keccak state");
        let n = 1usize << t.instance_bits;
        for (j, col) in dst.chunks_exact_mut(n).enumerate() {
            self.0[t.instance_bits as usize].push((lane + j, col));
        }
    }

    pub(super) fn write(self, rows: &impl Rows) {
        produce_planes(rows, self.0);
    }
}

struct PlaneJob<'a> {
    first: usize,
    count: usize,
    // At least 64 rows: one disjoint word slice per position. For smaller
    // blocks several planes fit in a word, so keep one slice per lane.
    dest: Vec<&'a mut [u64]>,
}

fn produce_planes(rows: &impl Rows, by_height: [Vec<(usize, &mut [u64])>; 32]) {
    let mut jobs = Vec::new();
    for (b, mut lanes) in by_height.into_iter().enumerate().rev() {
        if lanes.is_empty() {
            continue;
        }
        let n = 1usize << b;
        let first = offset(rows.count() as u64, b) as usize;
        assert!(first + n <= rows.count());
        assert_eq!(lanes.len(), 75);
        lanes.sort_unstable_by_key(|(index, _)| *index);
        let at = jobs.len();
        for y in (0..n).step_by(BAND) {
            jobs.push(PlaneJob {
                first: first + y,
                count: n.min(BAND),
                dest: Vec::with_capacity(if n >= 64 { 4800 } else { 75 }),
            });
        }
        let band_jobs = &mut jobs[at..];
        for (i, (index, dst)) in lanes.into_iter().enumerate() {
            assert_eq!(index, i);
            assert_eq!(dst.len(), n);
            if n < 64 {
                band_jobs[0].dest.push(dst);
            } else {
                for plane in dst.chunks_exact_mut(n / 64) {
                    for (job, slab) in band_jobs.iter_mut().zip(plane.chunks_mut(BAND / 64)) {
                        job.dest.push(slab);
                    }
                }
            }
        }
    }
    assert_eq!(
        jobs.iter().map(|job| job.count).sum::<usize>(),
        rows.count()
    );
    parallel::chunks_mut(&mut jobs, 1, |_, batch| {
        let job = &mut batch[0];
        let mut state = vec![[0u64; WORDS_PER_POSITION]; 1600];
        let mut work = vec![[0u64; WORDS_PER_POSITION]; 1600];
        for start in (0..job.count).step_by(ROWS_PER_STATE) {
            let n = job.count.min(ROWS_PER_STATE);
            let first = job.first + start;
            let words = n.div_ceil(64);
            for group in 0..2 {
                for lane in 0..25 {
                    for w in 0..words {
                        let mut packed = [0u64; 64];
                        for (i, dst) in packed.iter_mut().take(n.min(64)).enumerate() {
                            *dst = rows.row(first + w * 64 + i)[group * 25 + lane];
                        }
                        donor::__generic::transpose64(&mut packed);
                        for (bit, word) in packed.into_iter().enumerate() {
                            state[lane * 64 + bit][w] = word;
                        }
                    }
                }
                save_planes(&state, group, n, start / 64, &mut job.dest);
            }
            // The second group is the input. Keep it sliced for the 12 rounds.
            checkpoint_planes(&mut state, &mut work);
            save_planes(&state, 2, n, start / 64, &mut job.dest);
        }
    });
    #[cfg(feature = "profile-prover")]
    tracing::info!(rows = rows.count(), jobs = jobs.len(), "CPU Keccak pack");
}

fn save_planes(state: &[Position], group: usize, n: usize, start: usize, dst: &mut [&mut [u64]]) {
    if n >= 64 {
        let slices = &mut dst[group * 1600..(group + 1) * 1600];
        for (slice, words) in slices.iter_mut().zip(state) {
            slice[start..][..n / 64].copy_from_slice(&words[..n / 64]);
        }
    } else {
        // Padding rows may acquire nonzero bits during iota. Compress live
        // rows only, identical to the short-tile convention in pack_bits.
        let mask = (1u64 << n) - 1;
        for (lane, positions) in state.chunks_exact(64).enumerate() {
            let out = &mut dst[group * 25 + lane];
            for (word, bits) in out.iter_mut().zip(positions.chunks_exact(64 / n)) {
                *word = bits
                    .iter()
                    .enumerate()
                    .fold(0u64, |acc, (b, val)| acc | ((val[0] & mask) << (b * n)));
            }
        }
    }
}

// Same eight-word positions as donor::witness::block. Use the pinned
// theta/rho/pi map and lane ordering directly on these positions.
fn checkpoint_planes(state: &mut [Position], work: &mut [Position]) {
    use leanvm_verifier::keccak::along;
    use primitives::hash::{RC, positions::linear};
    for &rc in &RC[..crate::programs::keccak::HALF_ROUNDS] {
        linear(state, work, |a, b| std::array::from_fn(|k| a[k] ^ b[k]));
        for (lane, out) in state.chunks_exact_mut(64).enumerate() {
            let j = 64 * lane;
            let x = work[j..j + 64].as_flattened();
            let y = work[along(j, 1)..][..64].as_flattened();
            let z = work[along(j, 2)..][..64].as_flattened();
            for (i, word) in out.as_flattened_mut().iter_mut().enumerate() {
                *word = x[i] ^ (!y[i] & z[i]);
            }
        }
        for (bit, word) in state[..64].iter_mut().enumerate() {
            if (rc >> bit) & 1 != 0 {
                *word = word.map(|v| !v);
            }
        }
    }
}
