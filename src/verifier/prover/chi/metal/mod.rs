// SPDX-License-Identifier: MIT OR Apache-2.0
//! A proof owns its Metal allocation. CPU workers replay the next depth
//! into shared storage only after the previous command has completed.
use super::{
    BITS, Claim, Element, F128, Layer, MIXED, PACKS, PRODUCT_BITS, SKIP, add_mul, cache::Plane,
    eq_table, mixed_points,
};
use donor::rmfe::RMFE;
use std::{
    ffi::{c_char, c_void},
    ptr::NonNull,
    time::Instant,
};

// The CPU and GPU sum disjoint blocks concurrently. Only the first layer
// uses the initial split. Each proof measures its own subsequent splits.
const SKIP_GPU_PERCENT: usize = 55;

fn next_skip_blocks(total: usize, gpu: usize, gpu_seconds: f64, cpu_seconds: f64) -> usize {
    debug_assert!((1..total).contains(&gpu));
    // Missing device timestamps or a timer with insufficient resolution
    // must not move the entire workload to one processor.
    if !(gpu_seconds > 0.0 && cpu_seconds > 0.0) {
        return gpu;
    }
    let gpu_rate = gpu as f64 / gpu_seconds;
    let cpu_rate = (total - gpu) as f64 / cpu_seconds;
    if !((gpu_rate + cpu_rate).is_finite() && gpu_rate > 0.0 && cpu_rate > 0.0) {
        return gpu;
    }
    // Both processors need at least one block to measure the next layer.
    let share = gpu_rate / (gpu_rate + cpu_rate);
    ((total as f64 * share) as usize).clamp(1, total - 1)
}

pub(super) type Products = Vec<[F128; PRODUCT_BITS]>;
const _: () = assert!(
    BITS == 1600
        && PACKS == 32
        && PRODUCT_BITS == 47
        && SKIP == 4
        && MIXED == 65
        && SKIP_GPU_PERCENT < 100
        && size_of::<Element>() == 16
        && size_of::<Plane>() == 64
        && size_of::<F128>() == 16
);

unsafe extern "C" {
    fn zlk_create(
        source: *const c_char,
        skip: *const c_char,
        lut: *const [u32; 4],
        bytes: usize,
        blocks: u32,
        mapping: *mut *mut c_void,
    ) -> *mut c_void;
    fn zlk_skip_start(
        handle: *mut c_void,
        blocks: u32,
        weights: *const Element,
        slots: *const [u32; 2],
    ) -> bool;
    fn zlk_skip_finish(handle: *mut c_void, seconds: *mut f64) -> *const [[u64; 3]; MIXED];
    fn zlk_destroy(handle: *mut c_void);
    fn zlk_products(
        handle: *mut c_void,
        weights: *const F128,
        eq: *const F128,
        out: *mut F128,
        seconds: *mut f64,
    ) -> bool;
}

pub(super) struct Buffer {
    handle: NonNull<c_void>,
    mapping: NonNull<Plane>,
    count: usize,
    skip_blocks: usize,
}

// If CPU work unwinds, the GPU must finish reading the layer before
// its owner can mutate the mapping or release it.
struct PendingSkip<'a>(&'a Buffer);

impl Drop for PendingSkip<'_> {
    fn drop(&mut self) {
        // SAFETY: constructed only after a successful submission.
        unsafe { zlk_skip_finish(self.0.handle.as_ptr(), &mut 0.) };
    }
}

impl Buffer {
    pub(super) fn new(count: usize) -> Option<Self> {
        // Avoid dispatch latency on small layers. All offsets in the
        // position shader are u32 indices into a 32-pack block.
        if !(384..=u32::MAX as usize / (BITS * PACKS)).contains(&count)
            || std::env::var_os("ZOLTRAAK_DISABLE_METAL").is_some()
        {
            return None;
        }
        let source = concat!(include_str!("product.metal"), "\0");
        let skip = concat!("\n", include_str!("skip.metal"), "\0");
        let ones = u64::from(RMFE.embed(u16::MAX));
        let lut: [[u32; 4]; 512] = std::array::from_fn(|i| {
            let e = RMFE.embed(((i % 256) << (8 * (i / 256))) as u16);
            let mut linear = 0;
            for bit in 0..24 {
                if e >> bit & 1 == 1 {
                    linear ^= ones << bit;
                }
            }
            [e, linear as u32, (linear >> 32) as u32, 0]
        });
        let mut p = std::ptr::null_mut();
        let bytes = count * BITS * size_of::<Plane>();
        // SAFETY: the driver copies the source and embedding synchronously.
        // A successful allocation owns 'bytes' of CPU-visible Metal memory.
        let handle = NonNull::new(unsafe {
            zlk_create(
                source.as_ptr().cast(),
                skip.as_ptr().cast(),
                lut.as_ptr(),
                bytes,
                count as u32,
                &mut p,
            )
        })?;
        let mapping = NonNull::<Plane>::new(p.cast())?;
        // SAFETY: initialize the entire mapping before creating Rust references.
        unsafe { mapping.as_ptr().write_bytes(0, count * BITS) };
        Some(Self {
            handle,
            mapping,
            count,
            skip_blocks: (count * SKIP_GPU_PERCENT).div_ceil(100),
        })
    }

    pub(super) fn planes(&self) -> &[Plane] {
        // SAFETY: the mapping lives for the proof. Metal only reads these planes.
        unsafe { std::slice::from_raw_parts(self.mapping.as_ptr(), self.count * BITS) }
    }
    pub(super) fn planes_mut(&mut self) -> &mut [Plane] {
        // SAFETY: only the owner updates planes, after both reductions finish.
        unsafe { std::slice::from_raw_parts_mut(self.mapping.as_ptr(), self.count * BITS) }
    }

    pub(super) fn products(&mut self, claim: &Claim) -> Option<Products> {
        let eq = eq_table(&claim.point[SKIP + 1..]);
        assert!(claim.weights.len() >= BITS && eq.len() >= self.count);
        let mut result = vec![[F128::ZERO; PRODUCT_BITS]; PACKS];
        let mut seconds = 0.;
        // SAFETY: the driver reads BITS weights and count equality values.
        // It joins the last dispatch before returning, and only copies a
        // completed 32 x 47 table. Failure leaves the CPU input intact.
        let ok = unsafe {
            zlk_products(
                self.handle.as_ptr(),
                claim.weights.as_ptr(),
                eq.as_ptr(),
                result.as_mut_ptr().cast(),
                &mut seconds,
            )
        };
        if !ok {
            return None;
        }
        #[cfg(feature = "profile-prover")]
        tracing::info!(gpu_blocks = self.count, seconds, "Metal Product");
        Some(result)
    }

    pub(super) fn skip(
        &mut self,
        weights: &[Element],
        groups: &[Element],
    ) -> Option<Vec<[u64; 5]>> {
        let gpu_blocks = self.skip_blocks;
        if gpu_blocks == 0 {
            return None;
        }
        assert!(weights.len() >= BITS && groups.len() >= 2 * self.count);
        // Bit q selects binary pack q. A ternary digit of two keeps
        // both values of that coordinate.
        let masks = mixed_points().map(|mut point| {
            let mut mask = u16::MAX;
            for zeros in [0x5555u16, 0x3333, 0x0f0f, 0x00ff] {
                mask &= match point % 3 {
                    0 => zeros,
                    1 => !zeros,
                    _ => u16::MAX,
                };
                point /= 3;
            }
            mask
        });
        // Each thread evaluates one point of one half and writes it in the
        // CPU's order. The lanes of a SIMD group wait for the largest mask
        // among them, so put masks of equal weight together.
        let mut slots: [[u32; 2]; 2 * MIXED] = std::array::from_fn(|i| {
            let (half, point) = (i / MIXED, i % MIXED);
            [u32::from(masks[point]) << (16 * half), i as u32]
        });
        slots.sort_by_key(|[mask, _]| mask.count_ones());
        // SAFETY: the driver copies BITS weights and the slots before
        // returning. The CPU and GPU only read the shared input layer.
        let started = unsafe {
            zlk_skip_start(
                self.handle.as_ptr(),
                gpu_blocks as u32,
                weights.as_ptr(),
                slots.as_ptr(),
            )
        };
        if !started {
            self.skip_blocks = 0;
            return None;
        }
        let pending = PendingSkip(self);
        let start = Instant::now();
        let suffix = Layer {
            planes: &self.planes()[gpu_blocks * BITS..],
        };
        let cpu = suffix.skip_cpu(weights, &groups[2 * gpu_blocks..]);
        let cpu_seconds = start.elapsed().as_secs_f64();
        let mut seconds = 0.;
        // SAFETY: join before reading the output, including on failure.
        let out = unsafe { zlk_skip_finish(self.handle.as_ptr(), &mut seconds) };
        std::mem::forget(pending); // Already joined.
        if out.is_null() {
            self.skip_blocks = 0;
            return None;
        }
        // SAFETY: each GPU block wrote two groups of MIXED three-limb
        // polynomials. The output stays mapped until the next submission.
        let rows = unsafe { std::slice::from_raw_parts(out, 2 * gpu_blocks) };
        let mixed = parallel::map_reduce_with_state(
            gpu_blocks,
            || (),
            || vec![[0; 5]; MIXED],
            |(), mixed, block| {
                for half in 2 * block..2 * block + 2 {
                    for (sum, coeffs) in mixed.iter_mut().zip(&rows[half]) {
                        add_mul(sum, coeffs, &groups[half]);
                    }
                }
            },
            xor,
        );
        self.skip_blocks = next_skip_blocks(self.count, gpu_blocks, seconds, cpu_seconds);
        #[cfg(feature = "profile-prover")]
        tracing::info!(gpu_blocks, seconds, cpu_seconds, "Metal Skip");
        Some(xor(mixed, cpu))
    }
}

fn xor(mut a: Vec<[u64; 5]>, b: Vec<[u64; 5]>) -> Vec<[u64; 5]> {
    for (x, y) in a.as_flattened_mut().iter_mut().zip(b.as_flattened()) {
        *x ^= y;
    }
    a
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: exactly one owner of the retained handle.
        unsafe { zlk_destroy(self.handle.as_ptr()) }
    }
}

#[test]
fn skip_split_respects_rates_and_missing_timestamps() {
    assert_eq!(next_skip_blocks(400, 200, 1.0, 3.0), 300);
    assert_eq!(next_skip_blocks(400, 200, 3.0, 1.0), 100);
    assert_eq!(next_skip_blocks(400, 200, 1.0, 1e6), 399);
    assert_eq!(next_skip_blocks(400, 200, 1e6, 1.0), 1);
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(next_skip_blocks(400, 220, invalid, 1.0), 220);
        assert_eq!(next_skip_blocks(400, 220, 1.0, invalid), 220);
    }
}

#[test]
#[ignore = "requires an Apple Silicon Metal device"]
fn product_matches_cpu_after_reusing_the_layer() {
    const BLOCKS: usize = 385;
    let mut buffer = Buffer::new(BLOCKS).expect("Metal setup");
    let mut seed = 0x4abb9507u64;
    let mut word = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed
    };
    for _ in 0..2 {
        for v in buffer.planes_mut().as_flattened_mut() {
            *v = word();
        }
        let mut scalar = || F128::new(word(), word());
        let claim = Claim {
            point: (0..SKIP + 1 + 9).map(|_| scalar()).collect(),
            weights: (0..BITS).map(|_| scalar()).collect(),
            mu: [F128::ZERO; 16],
            value: F128::ZERO,
        };
        let layer = Layer {
            planes: buffer.planes(),
        };
        let field = super::PowerField::new(F128::new(11, 13)).unwrap();
        let weights: Vec<_> = claim.weights.iter().map(|&w| field.to_poly(w)).collect();
        let groups: Vec<_> = eq_table(&claim.point[SKIP..])
            .into_iter()
            .map(|g| field.to_poly(g))
            .collect();
        let products = layer.pack_products(&claim);
        let mixed = layer.skip_cpu(&weights, &groups);
        assert_eq!(buffer.products(&claim).expect("Metal Product"), products);
        assert_eq!(buffer.skip(&weights, &groups).expect("Metal Skip"), mixed);
        assert!((1..BLOCKS).contains(&buffer.skip_blocks));
        // Exercise both ends of the split and reuse a grown output buffer.
        let measured = buffer.skip_blocks;
        for prefix in [BLOCKS - 1, 1] {
            buffer.skip_blocks = prefix;
            assert_eq!(buffer.skip(&weights, &groups).expect("Metal Skip"), mixed);
        }
        buffer.skip_blocks = measured;
    }
}
