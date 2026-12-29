mod cpu;
use super::*;
use shape::{blocks, log, offset};
/// Pack ordinary per-instance frames into aligned dyadic tiles. Source offsets
/// count bits in the shared commitment.
pub fn pack_frames(program: &Program, frames: &[Vec<Vec<u64>>]) -> Result<(Header, Vec<u64>)> {
    pack(program, frames, 0, None)
}

pub(crate) struct KeccakInputBlocks {
    /// The selected set bits of the Keccak instance count.
    pub instances: usize,
    /// Disjoint half-open lane ranges. The caller checks that omitted lanes are zero.
    pub lanes: &'static [(usize, usize)],
}

/// A recursive parent has to authenticate and evaluate every child descriptor.
/// Spend up to 192 zero words to remove one, within the existing PCS domain.
#[cfg(any(test, feature = "recursion", feature = "xmss-root"))]
pub(crate) fn pack_recursive_frames(
    program: &Program,
    frames: &[Vec<impl std::ops::Deref<Target = [u64]> + Sync>],
    keccak_input: Option<KeccakInputBlocks>,
) -> Result<(Header, Vec<u64>)> {
    pack(program, frames, 192, keccak_input)
}

fn intervals(mut x: usize, end: usize) -> impl Iterator<Item = (usize, u8)> {
    std::iter::from_fn(move || {
        if x == end {
            return None;
        }
        let bits = (end - x).ilog2().min(x.trailing_zeros());
        let start = x;
        x += 1 << bits;
        Some((start, bits as u8))
    })
}

// Only a carry into a higher address bit can merge two existing tiles. Stop
// at a component boundary or when the remaining commitment space is exhausted.
fn padded_end(
    start: usize,
    end: usize,
    limit: usize,
    instances: usize,
    price: usize,
    spare: usize,
) -> usize {
    if price == 0 || end == limit {
        return end;
    }
    let mut best = end;
    let mut cost = price * intervals(start, end).count();
    let mut candidate = end;
    while candidate < limit {
        candidate += 1 << candidate.trailing_zeros();
        if candidate > limit || candidate - end > spare / instances {
            break;
        }
        let extra = (candidate - end) * instances;
        if extra >= cost {
            break;
        }
        let next_cost = extra + price * intervals(start, candidate).count();
        if next_cost < cost {
            best = candidate;
            cost = next_cost;
        }
    }
    best
}

/// Read the component-major WG2 witness buffer without copying frame contents.
/// Zero-width components still have a well-defined invocation count.
pub fn pack_wg2(
    program: &Program,
    components: &[zoltraak_witness_runtime::allocation::ComponentRange],
    witness: &[u64],
) -> Result<(Header, Vec<u64>)> {
    let frames = wg2_rows(components, witness)?;
    pack(program, &frames, 0, None)
}

// The packer only needs read access to each frame. WG2 already stores
// its rows at a fixed stride, so avoid allocating and walking one slice
// descriptor per invocation. Recursive callers can still edit a row list.
trait Rows: Sync {
    fn count(&self) -> usize;
    fn row(&self, index: usize) -> &[u64];
    fn uniform(&self, width: usize) -> bool;

    // The fast path consumes complete, consecutive WG2 records.
    fn use_keccak_planes(&self) -> bool {
        false
    }
}

impl<T: std::ops::Deref<Target = [u64]> + Sync> Rows for Vec<T> {
    fn count(&self) -> usize {
        self.len()
    }

    fn row(&self, index: usize) -> &[u64] {
        &self[index]
    }

    fn uniform(&self, width: usize) -> bool {
        self.iter().all(|row| row.len() == width)
    }
}

struct StridedRows<'a> {
    words: &'a [u64],
    count: usize,
    stride: usize,
}

impl<'a> StridedRows<'a> {
    fn frame(&self, index: usize) -> &'a [u64] {
        let start = index * self.stride;
        &self.words[start..start + self.stride]
    }
}

impl Rows for StridedRows<'_> {
    fn count(&self) -> usize {
        self.count
    }

    fn row(&self, index: usize) -> &[u64] {
        self.frame(index)
    }

    fn uniform(&self, width: usize) -> bool {
        self.stride == width
    }

    fn use_keccak_planes(&self) -> bool {
        cfg!(all(target_os = "macos", target_arch = "aarch64")) && self.count >= cpu::MIN_ROWS
    }
}

#[cfg(feature = "recursion")]
pub(crate) fn wg2_frames<'a>(
    components: &[zoltraak_witness_runtime::allocation::ComponentRange],
    witness: &'a [u64],
) -> Result<Vec<Vec<&'a [u64]>>> {
    Ok(wg2_rows(components, witness)?
        .into_iter()
        .map(|rows| (0..rows.count).map(|i| rows.frame(i)).collect())
        .collect())
}

fn wg2_rows<'a>(
    components: &[zoltraak_witness_runtime::allocation::ComponentRange],
    witness: &'a [u64],
) -> Result<Vec<StridedRows<'a>>> {
    let mut frames = Vec::with_capacity(components.len());
    let mut next = 0;
    for c in components {
        let stride = c.stride.witness;
        let end = c
            .count
            .checked_mul(stride)
            .and_then(|len| c.base.witness.checked_add(len))
            .ok_or(crate::Error::Statement("WG2 frame length overflow"))?;
        shape::ensure(
            c.count <= u32::MAX as usize && c.base.witness == next && end <= witness.len(),
            "WG2 component range",
        )?;
        frames.push(StridedRows {
            words: &witness[next..end],
            count: c.count,
            stride,
        });
        next = end;
    }
    shape::ensure(next == witness.len(), "WG2 witness length")?;
    Ok(frames)
}

// The three states need not be consecutive in the sorted commitment.
fn keccak_lane(t: &Tile) -> Option<usize> {
    let x = usize::try_from(t.local.offset).ok()?;
    let group = keccak::STATES
        .iter()
        .position(|&s| (s..s + keccak::BITS).contains(&x))?;
    let lane = (x - keccak::STATES[group]) / 64;
    let width = 1usize.checked_shl(u32::from(t.local.free_bits.checked_sub(6)?))?;
    (x.is_multiple_of(64) && width <= 25 - lane).then_some(group * 25 + lane)
}

fn pack(
    program: &Program,
    frames: &[impl Rows],
    tile_price: usize,
    keccak_input: Option<KeccakInputBlocks>,
) -> Result<(Header, Vec<u64>)> {
    shape::ensure(
        frames.len() == program.components.len(),
        "tiled frame component count",
    )?;
    shape::ensure(program.input_bits <= 32, "tiled frame width")?;
    let width = 1usize << program.input_bits;
    let mut spare = 0;
    if tile_price != 0 {
        let live = program
            .components
            .iter()
            .zip(frames)
            .try_fold(0usize, |total, (c, rows)| {
                let width = if rows.count() == 0 {
                    0
                } else {
                    rows.row(0).len()
                };
                let words = width.checked_add(25 * usize::from(c.keccak))?;
                let mut used = words.checked_mul(rows.count())?;
                if let (true, Some(s)) = (c.keccak, &keccak_input) {
                    let kept: usize = s.lanes.iter().map(|(lo, hi)| hi - lo).sum();
                    used -= (25 - kept) * s.instances;
                }
                total.checked_add(used)
            })
            .ok_or(crate::Error::Statement("tiled commitment size"))?;
        spare = live
            .checked_next_power_of_two()
            .ok_or(crate::Error::Statement("tiled commitment size"))?
            - live;
    }
    let mut tiles = Vec::new();
    let mut ymax = 0;
    let mut keccak_id = None;
    for (id, (c, rows)) in program.components.iter().zip(frames).enumerate() {
        let n = rows.count();
        if n == 0 {
            continue;
        }
        let words = rows.row(0).len();
        shape::ensure(
            n <= u32::MAX as usize
                && rows.uniform(words)
                && (!c.mul256 || words == 16)
                && (!c.keccak || words == 50),
            "tiled frame shape",
        )?;
        ymax = ymax.max(log(n as u64));
        let ranges = if c.keccak {
            shape::ensure(
                keccak_id.replace(id).is_none(),
                "multiple Keccak components",
            )?;
            keccak::STATES
                .map(|start| (start / 64, keccak::BITS / 64))
                .to_vec()
        } else {
            vec![(0, words)]
        };
        for (start, len) in ranges {
            if len == 0 {
                continue;
            }
            shape::ensure(
                len <= width / 64 && start <= width / 64 - len,
                "tiled frame width",
            )?;
            let end = start + len;
            let limit = if c.custom() { end } else { width / 64 };
            let first_tile = tiles.len();
            for (b, _) in blocks(n as u64) {
                let instances = 1 << b;
                let padded = padded_end(start, end, limit, instances, tile_price, spare);
                spare -= (padded - end) * instances;
                let mut emit = |(x, a)| {
                    tiles.push(Tile {
                        component: id as u32,
                        local: Interval {
                            offset: (x * 64) as u64,
                            free_bits: a + 6,
                        },
                        instance_bits: b as u8,
                        source_offset: 0,
                    });
                };
                if let Some(s) = &keccak_input
                    && c.keccak
                    && start * 64 == keccak::INPUT
                    && s.instances & instances != 0
                {
                    for &(lo, hi) in s.lanes {
                        intervals(start + lo, start + hi).for_each(&mut emit);
                    }
                } else {
                    intervals(start, padded).for_each(emit);
                }
            }
            // Preserve the canonical source order of the compact packer on ties.
            tiles[first_tile..]
                .sort_unstable_by_key(|t| (t.local.offset, std::cmp::Reverse(t.instance_bits)));
        }
    }
    let word_log = |t: &Tile| t.local.free_bits + t.instance_bits - 6;
    tiles.sort_by_key(|t| std::cmp::Reverse(word_log(t)));
    let mut total = 0;
    for t in &mut tiles {
        t.source_offset = (total as u64) << 6;
        total += 1usize << word_log(t);
    }
    let word_bits = log(total as u64);
    let mut words = vec![0u64; stack_words(total, word_bits.max(leanvm_verifier::MIN_STACKED_LOG))];
    words.truncate(total);
    let mut cpu_id = None;
    let mut checkpoints = Vec::new();
    if let Some(id) = keccak_id {
        let rows = &frames[id];
        let complete = tile_price == 0 && keccak_input.is_none();
        if complete && rows.use_keccak_planes() && rows.count() * 75 >= words.len().div_ceil(2) {
            // Allocate backing pages in contiguous chunks before the first
            // strided stores. Only do this when Keccak owns most of the stack.
            parallel::chunks_mut(&mut words, 1 << 17, |_, part| {
                for word in part.iter_mut().step_by(512) {
                    *word = 0;
                }
            });
            cpu_id = Some(id);
        } else {
            let n = rows.count();
            const BLOCK: usize = donor::witness::BLOCK;
            checkpoints = parallel::map_collect(n.div_ceil(BLOCK), |g| {
                let inputs = (g * BLOCK..((g + 1) * BLOCK).min(n))
                    .map(|i| rows.row(i)[25..50].try_into().unwrap())
                    .collect::<Vec<[u64; 25]>>();
                donor::witness::block_lanes(crate::programs::keccak::HALF_ROUNDS, &inputs)
                    .split_off(25 * BLOCK)
            });
        }
    }
    let mut planes = cpu::Planes::default();
    let mut rest = words.as_mut_slice();
    let mut jobs = Vec::new();
    let workers = parallel::num_threads();
    for t in &tiles {
        let (dst, tail) = rest.split_at_mut(1 << word_log(t));
        rest = tail;
        if cpu_id == Some(t.component as usize) {
            planes.push(t, dst);
            continue;
        }
        let n = 1usize << t.instance_bits;
        // Both the chunk length and the column height are powers of two.
        // A word job owns whole columns or a slice of a single tall column.
        // The bit transpose still needs a complete column.
        let chunk = if workers == 1 {
            dst.len()
        } else if program.whole_word(t) {
            8192
        } else {
            n.max(8192)
        };
        queue_chunks(dst, n, chunk, |start, part| jobs.push((t, start, part)));
    }
    if let Some(id) = cpu_id {
        planes.write(&frames[id]);
    }
    // Tiles are largest first, but pool claims are widest at the start.
    // Dispatch small tiles first so the long copies reach more workers.
    // This only changes scheduling, never the offsets in the commitment.
    if workers > 1 {
        jobs.reverse();
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (t, start, dst) = &mut job[0];
        let rows = &frames[t.component as usize];
        let n = 1usize << t.instance_bits;
        let first = *start / n;
        let y = (*start % n) + offset(rows.count() as u64, t.instance_bits as usize) as usize;
        let x = t.local.offset as usize;
        let component = &program.components[t.component as usize];
        if program.whole_word(t) {
            let x = x / 64 + first;
            let live = rows.row(0).len().saturating_sub(x);
            for (j, col) in dst.chunks_mut(n).take(live).enumerate() {
                for (i, d) in col.iter_mut().enumerate() {
                    *d = rows.row(y + i)[x + j];
                }
            }
        } else if component.keccak && x & !((1 << 11) - 1) == keccak::MIDDLE {
            let lane = (x - keccak::MIDDLE) / 64 + first;
            pack_bits(dst, n, |i, j| {
                let i = y + i;
                let block = donor::witness::BLOCK;
                checkpoints[i / block][(lane + j) * block + i % block]
            });
        } else {
            let lane = if component.keccak {
                if x >= keccak::OUTPUT {
                    (x - keccak::OUTPUT) / 64
                } else {
                    25 + (x - keccak::INPUT) / 64
                }
            } else {
                x / 64
            } + first;
            let live = (dst.len() / n).min(rows.row(0).len().saturating_sub(lane));
            pack_bits(&mut dst[..live * n], n, |i, j| rows.row(y + i)[lane + j]);
        }
    });
    Ok((
        Header {
            word_bits: word_bits as u8,
            instance_bits: ymax as u8,
            tiles,
        },
        words,
    ))
}

// On tall whole-word tiles, queue the same row interval from neighboring
// columns together. They read adjacent words in the same WG2 frames. Each
// destination chunk remains a separate job at its original column offset.
fn queue_chunks<'a>(
    dst: &'a mut [u64],
    height: usize,
    chunk: usize,
    mut push: impl FnMut(usize, &'a mut [u64]),
) {
    if height <= chunk || dst.len() <= height {
        for (j, part) in dst.chunks_mut(chunk).enumerate() {
            push(j * chunk, part);
        }
        return;
    }

    // Tiles, column heights and chunk lengths are powers of two.
    assert!(height.is_multiple_of(chunk) && dst.len().is_multiple_of(height));
    let mut columns: Vec<_> = dst
        .chunks_exact_mut(height)
        .map(|col| col.chunks_exact_mut(chunk))
        .collect();
    for row in (0..height).step_by(chunk) {
        for (j, col) in columns.iter_mut().enumerate() {
            push(j * height + row, col.next().unwrap());
        }
    }
}

/// A tile has one output word per instance per input lane. For large tiles,
/// transpose a cache line of adjacent instance words together, keeping the
/// same source frames hot across lanes and writing each output line in full.
fn pack_bits(dst: &mut [u64], n: usize, read: impl Fn(usize, usize) -> u64) {
    match n / 64 {
        0 => {
            for (j, lane) in dst.chunks_exact_mut(n).enumerate() {
                let mut plane = [0; 64];
                for (i, w) in plane[..n].iter_mut().enumerate() {
                    *w = read(i, j);
                }
                donor::__generic::transpose64(&mut plane);
                for (d, bits) in lane.iter_mut().zip(plane.chunks_exact(64 / n)) {
                    *d = bits
                        .iter()
                        .enumerate()
                        .fold(0, |w, (b, v)| w | (v << (b * n)));
                }
            }
        }
        1 => pack_full::<1>(dst, n, read),
        2 => pack_full::<2>(dst, n, read),
        4 => pack_full::<4>(dst, n, read),
        _ => pack_full::<8>(dst, n, read),
    }
}

fn pack_full<const GROUPS: usize>(dst: &mut [u64], n: usize, read: impl Fn(usize, usize) -> u64) {
    for first in (0..n).step_by(64 * GROUPS) {
        for (j, lane) in dst.chunks_exact_mut(n).enumerate() {
            let planes: [[u64; 64]; GROUPS] = std::array::from_fn(|g| {
                let mut plane = std::array::from_fn(|i| read(first + 64 * g + i, j));
                donor::__generic::transpose64(&mut plane);
                plane
            });
            for (bit, col) in lane.chunks_exact_mut(n / 64).enumerate() {
                let line = std::array::from_fn::<_, GROUPS, _>(|g| planes[g][bit]);
                col[first / 64..][..GROUPS].copy_from_slice(&line);
            }
        }
    }
}

#[cfg(test)]
fn partial_keccak_fixture(count: usize) -> (Program, Vec<u64>, Header, Vec<u64>) {
    let program = Program {
        profile: Profile::default(),
        input_bits: 13,
        output_bits: 0,
        tuple_words: 2,
        components: vec![Component {
            keccak: true,
            mul256: false,
            slots: [0, 0],
        }],
        tensor: vec![],
    };
    let input: Vec<_> = (0..count * 50)
        .map(|i| (1 + i as u64).wrapping_mul(0xc36b778c792abd23))
        .collect();
    let rows = input.chunks_exact(50).map(|row| row.to_vec()).collect();
    let (header, words) = pack_frames(&program, &[rows]).unwrap();
    (program, input, header, words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_planes_match_checkpoint_packing_on_short_and_tall_tiles() {
        for count in [1, 63, 64, 65, 127, 513, 4095, 4096, 4097, 8831] {
            let (_, input, header, expected) = partial_keccak_fixture(count);
            let rows = StridedRows {
                words: &input,
                count,
                stride: 50,
            };
            let mut actual = vec![u64::MAX; expected.len()];
            let mut planes = cpu::Planes::default();
            let mut rest = actual.as_mut_slice();
            for t in &header.tiles {
                let (dst, tail) = rest.split_at_mut(1 << (t.local.free_bits + t.instance_bits - 6));
                planes.push(t, dst);
                rest = tail;
            }
            assert!(rest.is_empty());
            planes.write(&rows);
            assert!(actual == expected, "Keccak rows {count}");
        }
    }

    #[test]
    fn coalescing_preserves_packed_frames_and_stays_in_the_compact_domain() {
        check_frames([13, 9, 7], 13);
        // Two tall blocks use full groups at nonzero row and column offsets.
        // The smaller blocks also exercise partial and zero-padded columns.
        check_frames([771, 137, 7], 29);

        // Near a power of two the width that would save a descriptor may be unaffordable.
        assert_eq!(padded_end(0, 7, 16, 8, 192, 7), 7);
        assert_eq!(padded_end(0, 7, 16, 8, 192, 8), 8);
    }

    fn check_frames(counts: [usize; 3], width: usize) {
        let program = Program {
            profile: Profile::default(),
            input_bits: 11,
            output_bits: 0,
            tuple_words: 2,
            components: vec![
                Component {
                    keccak: false,
                    mul256: false,
                    slots: [0, 0]
                };
                3
            ],
            tensor: vec![],
        };
        let frames: Vec<Vec<Vec<_>>> = counts
            .into_iter()
            .map(|n| {
                (0..n)
                    .map(|i| {
                        (0..width)
                            .map(|j| (1 + i + 17 * j) as u64)
                            .map(|v| v.wrapping_mul(0xc36b778c792abd23))
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let (compact, live) = pack_frames(&program, &frames).unwrap();
        let (padded, source) = pack_recursive_frames(&program, &frames, None).unwrap();
        assert!(padded.tiles.len() < compact.tiles.len());
        assert!(source.len() > live.len());
        assert_eq!(padded.word_bits, compact.word_bits);
        let mut seen = [0; 3];
        for t in padded.tiles {
            let c = t.component as usize;
            let n = 1 << t.instance_bits;
            let y = offset(frames[c].len() as u64, t.instance_bits as usize) as usize;
            for j in 0..1 << t.local.free_bits {
                let x = t.local.offset as usize + j;
                for i in 0..n {
                    let addr = t.source_offset as usize + (j / 64 * n + i) * 64 + j % 64;
                    let row = &frames[c][y + i];
                    let actual = source[addr / 64] >> (addr % 64) & 1;
                    let expected = row.get(x / 64).map(|v| v >> (x % 64) & 1);
                    assert_eq!(actual, expected.unwrap_or(0));
                    seen[c] += usize::from(expected.is_some());
                }
            }
        }
        assert_eq!(seen, counts.map(|n| n * width * 64));
    }

    #[test]
    fn tall_word_jobs_keep_their_offsets_across_columns() {
        let mut dst = [0; 32];
        let mut jobs = Vec::new();
        queue_chunks(&mut dst, 8, 2, |start, part| jobs.push((start, part)));
        let order: Vec<_> = jobs.iter().map(|(start, _)| *start).collect();
        assert_eq!(
            order,
            [0, 8, 16, 24, 2, 10, 18, 26, 4, 12, 20, 28, 6, 14, 22, 30]
        );
        for (start, part) in jobs.into_iter().rev() {
            assert_eq!(part.len(), 2);
            for (i, word) in part.iter_mut().enumerate() {
                *word = (start + i + 1) as u64;
            }
        }
        assert_eq!(dst, std::array::from_fn(|i| i as u64 + 1));
    }

    #[test]
    fn strided_word_jobs_cover_tall_columns_and_empty_rows() {
        use zoltraak_witness_runtime::allocation::{ComponentRange, Layout};

        let program = Program {
            profile: Profile::default(),
            input_bits: 10,
            output_bits: 0,
            tuple_words: 2,
            components: vec![
                Component {
                    keccak: false,
                    mul256: false,
                    slots: [0, 0],
                };
                4
            ],
            tensor: vec![],
        };
        let mut base = Layout::ZERO;
        let mut ranges = [(3, 2), (7, 0), (0, 5), (49_155, 7)].map(|(count, witness)| {
            let stride = Layout {
                witness,
                ..Layout::ZERO
            };
            let range = ComponentRange {
                count,
                base,
                stride,
            };
            base.witness += count * witness;
            range
        });
        let witness: Vec<u64> = (1..=base.witness as u64).collect();
        let (header, packed) = pack_wg2(&program, &ranges, &witness).unwrap();
        assert_eq!(packed.len(), witness.len());
        let mut seen = 0;
        for t in header.tiles {
            let c = &ranges[t.component as usize];
            let first = offset(c.count as u64, t.instance_bits as usize) as usize;
            let height = 1 << t.instance_bits;
            let width = 1 << (t.local.free_bits - 6);
            assert_eq!(t.source_offset as usize / 64, seen);
            for j in 0..width {
                let lane = t.local.offset as usize / 64 + j;
                for row in first..first + height {
                    assert_eq!(
                        packed[seen],
                        witness[c.base.witness + row * c.stride.witness + lane]
                    );
                    seen += 1;
                }
            }
        }
        assert_eq!(seen, witness.len());
        assert!(pack_wg2(&program, &ranges, &witness[1..]).is_err());
        ranges[3].base.witness -= 1;
        assert!(pack_wg2(&program, &ranges, &witness).is_err());
    }

    #[test]
    fn packed_lanes_keep_the_instance_low_bit_order() {
        let read =
            |i: usize, j: usize| (i as u64 + 31 * j as u64 + 1).wrapping_mul(0xbebcd143a271945b);
        for bits in 0..=11 {
            let n = 1 << bits;
            let mut actual = vec![u64::MAX; 3 * n];
            pack_bits(&mut actual, n, read);
            for (j, lane) in actual.chunks_exact(n).enumerate() {
                for bit in 0..64 {
                    for i in 0..n {
                        let b = bit * n + i;
                        assert_eq!(lane[b / 64] >> (b % 64) & 1, read(i, j) >> bit & 1);
                    }
                }
            }
        }
    }
}
