// SPDX-License-Identifier: MIT OR Apache-2.0
//! The paired half-rounds run backwards. Keep just the pre-chi planes
//! for the current depth. Their three readers finish before the next
//! update. The opening reads the original witness directly.
use super::super::Part;
use crate::{
    programs::keccak::HALF_ROUNDS,
    verifier::keccak::{BITS, INPUT, MIDDLE, OUTPUT},
};
use keccak256::{PI, RC, RHO};

const WORDS: usize = 8;
pub(super) type Plane = [u64; WORDS];

pub(in crate::verifier::prover) struct Cache {
    storage: Storage,
    n: usize,
    remaining: usize,
}

enum Storage {
    Cpu(Vec<Plane>),
    #[cfg(all(feature = "metal", target_os = "macos", target_arch = "aarch64"))]
    Metal(super::metal::Buffer),
}
impl Cache {
    pub(in crate::verifier::prover) fn new(p: &Part) -> Self {
        let count = p.n.div_ceil(256);
        let cpu = || Storage::Cpu(vec![[0; WORDS]; count * BITS]);
        cfg_select! {
            all(feature = "metal", target_os = "macos", target_arch = "aarch64") => {
                let storage = super::metal::Buffer::new(count)
                    .map(Storage::Metal)
                    .unwrap_or_else(cpu);
            }
            _ => {
                let storage = cpu();
            }
        }
        let mut cache = Self {
            storage,
            n: p.n,
            remaining: HALF_ROUNDS,
        };
        parallel::chunks_mut(cache.planes_mut(), BITS, |g, dst| {
            for (j, plane) in dst.iter_mut().enumerate() {
                *plane = endpoints(p, g, j, MIDDLE, OUTPUT);
            }
        });
        cache
    }

    pub(in crate::verifier::prover) fn written(&self) -> usize {
        self.n.div_ceil(256)
    }
    fn planes_mut(&mut self) -> &mut [Plane] {
        match &mut self.storage {
            Storage::Cpu(v) => v,
            #[cfg(all(feature = "metal", target_os = "macos", target_arch = "aarch64"))]
            Storage::Metal(b) => b.planes_mut(),
        }
    }
    pub(super) fn layer(&self) -> super::Layer<'_> {
        let planes = match &self.storage {
            Storage::Cpu(v) => v.as_slice(),
            #[cfg(all(feature = "metal", target_os = "macos", target_arch = "aarch64"))]
            Storage::Metal(b) => b.planes(),
        };
        super::Layer { planes }
    }
    #[cfg(all(feature = "metal", target_os = "macos", target_arch = "aarch64"))]
    pub(super) fn metal_products(
        &mut self,
        claim: &super::Claim,
    ) -> Option<super::metal::Products> {
        match &mut self.storage {
            Storage::Cpu(_) => None,
            Storage::Metal(b) => b.products(claim),
        }
    }

    pub(super) fn skip_mixed(
        &mut self,
        weights: &[super::Element],
        groups: &[super::Element],
    ) -> Vec<[u64; 5]> {
        #[cfg(all(feature = "metal", target_os = "macos", target_arch = "aarch64"))]
        if let Storage::Metal(b) = &mut self.storage
            && let Some(mixed) = b.skip(weights, groups)
        {
            return mixed;
        }
        self.layer().skip_cpu(weights, groups)
    }

    pub(super) fn previous(&mut self, depth: usize) {
        assert_eq!(self.remaining, depth + 1);
        self.remaining = depth;
        let n = self.n;
        parallel::chunks_mut(self.planes_mut(), BITS, |g, slot| {
            step(slot, depth, (n - 256 * g).min(256));
        });
    }
}

pub(super) fn initial(p: &Part, g: usize, j: usize) -> Plane {
    endpoints(p, g, j, INPUT, MIDDLE)
}

// Interleave two sixteen-instance packs from each half.
#[inline]
fn pair(a: u64, b: u64) -> u64 {
    (a & 0xffff) | (b & 0xffff) << 16 | (a & 0xffff_0000) << 16 | (b & 0xffff_0000) << 32
}

fn endpoints(p: &Part, g: usize, j: usize, a: usize, b: usize) -> Plane {
    let read = |base: usize, w: usize| match p.input.get(base + j) {
        Some(v) => v.get(4 * g + w / 2).copied().unwrap_or(0) >> (32 * (w % 2)),
        _ => 0,
    };
    std::array::from_fn(|w| pair(read(a, w), read(b, w)))
}

#[inline(always)]
fn xor3(a: Plane, b: Plane, c: Plane) -> Plane {
    std::array::from_fn(|w| a[w] ^ b[w] ^ c[w])
}

// On column parities theta has order 192 for Keccak-f[1600]. Apply its
// inverse as the seven powers of two in 191. Each power shifts the column
// and bit indices by the same stride. The two arrays never alias.
fn parity_pass<const S: usize>(src: &[Plane; 320], dst: &mut [Plane; 320]) {
    for x in 0..5 {
        let l = 64 * ((x + 5 - S % 5) % 5);
        let r = 64 * ((x + S) % 5);
        for z in 0..64 {
            dst[64 * x + z] = xor3(src[64 * x + z], src[l + z], src[r + (z + 64 - S % 64) % 64]);
        }
    }
}

fn step(slot: &mut [Plane], depth: usize, live: usize) {
    let mut a = [[0; WORDS]; BITS];
    if depth + 1 == HALF_ROUNDS {
        // The first layer starts directly at (S12, S24).
        a.copy_from_slice(slot);
    } else {
        // The slot contains the next layer's input to chi. Undo pi and rho.
        for lane in 0..25 {
            for z in 0..64 {
                a[64 * lane + z] = slot[64 * PI[lane] + ((z + RHO[lane] as usize) & 63)];
            }
        }
        let mut p = std::array::from_fn(|j| {
            xor3(xor3(a[j], a[j + 320], a[j + 640]), a[j + 960], a[j + 1280])
        });
        let mut q = [[0; WORDS]; 320];
        parity_pass::<1>(&p, &mut q);
        parity_pass::<2>(&q, &mut p);
        parity_pass::<4>(&p, &mut q);
        parity_pass::<8>(&q, &mut p);
        parity_pass::<16>(&p, &mut q);
        parity_pass::<32>(&q, &mut p);
        parity_pass::<128>(&p, &mut q);
        for x in 0..5 {
            for z in 0..64 {
                let l = q[64 * ((x + 4) % 5) + z];
                let r = q[64 * ((x + 1) % 5) + ((z + 63) & 63)];
                for y in 0..5 {
                    let j = 320 * y + 64 * x + z;
                    a[j] = xor3(a[j], l, r);
                }
            }
        }
    }
    // Undo only the constant of the corresponding half, never padding.
    for h in 0..2 {
        let mask: Plane = std::array::from_fn(|w| {
            let m = (1u64 << live.saturating_sub(w * 32).min(32)) - 1;
            if h == 0 { pair(m, 0) } else { pair(0, m) }
        });
        let mut rc = RC[depth + h * HALF_ROUNDS];
        while rc != 0 {
            let z = rc.trailing_zeros() as usize;
            for w in 0..WORDS {
                a[z][w] ^= mask[w];
            }
            rc &= rc - 1;
        }
    }
    // Compute all five inverse-chi outputs together, reading each lane once.
    const WIDTH: usize = 64 * WORDS;
    for (inputs, outputs) in a.chunks_exact(320).zip(slot.chunks_exact_mut(320)) {
        let [a, b, c, d, e] = inputs.as_flattened().as_chunks::<WIDTH>().0 else {
            unreachable!()
        };
        let [v, w, x, y, z] = outputs.as_flattened_mut().as_chunks_mut::<WIDTH>().0 else {
            unreachable!()
        };
        for i in 0..WIDTH {
            v[i] = a[i] ^ (!b[i] & (c[i] ^ (!d[i] & e[i])));
            w[i] = b[i] ^ (!c[i] & (d[i] ^ (!e[i] & a[i])));
            x[i] = c[i] ^ (!d[i] & (e[i] ^ (!a[i] & b[i])));
            y[i] = d[i] ^ (!e[i] & (a[i] ^ (!b[i] & c[i])));
            z[i] = e[i] ^ (!a[i] & (b[i] ^ (!c[i] & d[i])));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use donor::witness::{BLOCK, block_lanes};

    fn fixture(n: usize) -> Part<'static> {
        let mut columns = vec![vec![0; n.div_ceil(64)]; OUTPUT + BITS];
        let mut seed = 7u64;
        for first in (0..n).step_by(BLOCK) {
            let states: Vec<[u64; 25]> = (first..n.min(first + BLOCK))
                .map(|_| {
                    std::array::from_fn(|_| {
                        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                        seed
                    })
                })
                .collect();
            let checkpoints = block_lanes(HALF_ROUNDS, &states);
            for (i, a) in states.into_iter().enumerate() {
                let mut end = a;
                keccak256::keccak_f(&mut end);
                for j in 0..BITS {
                    let m = checkpoints[(25 + j / 64) * BLOCK + i];
                    for (base, lane) in [(INPUT, a[j / 64]), (MIDDLE, m), (OUTPUT, end[j / 64])] {
                        columns[base + j][(first + i) / 64] |= ((lane >> (j % 64)) & 1) << (i % 64);
                    }
                }
            }
        }
        Part {
            n,
            packed: None,
            input: columns,
            channels: Default::default(),
        }
    }

    #[test]
    fn replay_matches_every_forward_layer() {
        use donor::__generic::xor8;
        use leanvm_verifier::keccak::along;
        use primitives::hash::positions::linear;
        for n in [1, 16, 17, 31, 32, 33, 64, 255, 256, 257, 1025] {
            let p = fixture(n);
            let mut cache = Cache::new(&p);
            let mut expected = Vec::new();
            for g in 0..cache.written() {
                let mut state: Vec<_> = (0..BITS).map(|j| initial(&p, g, j)).collect();
                let mut layers = Vec::new();
                for depth in 0..HALF_ROUNDS {
                    let mut u = vec![[0; WORDS]; BITS];
                    linear(&state, &mut u, xor8);
                    for j in 0..BITS {
                        for w in 0..WORDS {
                            state[j][w] = u[j][w] ^ (!u[along(j, 1)][w] & u[along(j, 2)][w]);
                        }
                    }
                    for z in 0..64 {
                        for w in 0..WORDS {
                            let live = n.saturating_sub(256 * g + 32 * w).min(32);
                            let mask = (1u64 << live) - 1;
                            for h in 0..2 {
                                if RC[depth + h * HALF_ROUNDS] >> z & 1 == 1 {
                                    state[z][w] ^=
                                        if h == 0 { pair(mask, 0) } else { pair(0, mask) };
                                }
                            }
                        }
                    }
                    layers.push(u);
                }
                expected.push(layers);
            }
            for depth in (0..HALF_ROUNDS).rev() {
                cache.previous(depth);
                for (g, layers) in expected.iter().enumerate() {
                    assert!(
                        cache.layer().state(g) == layers[depth].as_flattened(),
                        "n={n} g={g} depth={depth}"
                    );
                }
            }
        }
    }
}
