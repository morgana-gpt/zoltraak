//! Bit scatter with instance-low columns. Only actual local prefixes
//! and actual instances are stored, including in heterogeneous programs.
mod words;
use super::*;
use crate::verifier::shape::offset;
use primitives::bit_fold::{BLOCK, BitFold};
use primitives::field::{F64x8, F128x8, Prod8};
type Column = Vec<u64>;
#[derive(Clone)]
pub(super) enum Values {
    Constant(F128),
    Bits(Vec<u64>),
    Fields(Vec<F128>),
}
impl Values {
    fn zero(bit: bool, n: usize) -> Self {
        if bit {
            Self::Bits(vec![0; n.div_ceil(64)])
        } else {
            Self::Fields(vec![F128::ZERO; n])
        }
    }
    pub fn field(&self, i: usize) -> F128 {
        match self {
            Self::Constant(v) => *v,
            Self::Bits(v) => F128::from(F64((v[i / 64] >> (i % 64)) & 1)),
            Self::Fields(v) => v[i],
        }
    }
    pub fn bits(&self) -> &[u64] {
        match self {
            Self::Bits(v) => v,
            _ => unreachable!(),
        }
    }
}
pub(super) enum Packed<'a> {
    Generated(generated::Generated<'a>),
    Mul256(generated::Columns),
    Words(words::Words<'a>),
}

impl Packed<'_> {
    pub fn groups(&self) -> usize {
        match self {
            Self::Generated(g) => g.groups(),
            Self::Mul256(_) => 0,
            Self::Words(w) => w.groups(),
        }
    }
    pub fn boolean(&self, row: usize, channel: usize, first: usize, out: &mut [u64]) {
        match self {
            Self::Generated(g) => g.boolean(row, channel, first, out),
            Self::Mul256(_) => unreachable!("no Boolean gates on the fixed Mul256 port"),
            Self::Words(w) => w.boolean(row, channel, first, out),
        }
    }
}
pub(super) struct Part<'a> {
    pub packed: Option<Packed<'a>>,
    pub n: usize,
    pub input: Vec<Column>,
    pub channels: [Vec<Values>; 6],
}
enum Map {
    Constant(F128),
    Boolean {
        constant: bool,
        columns: Vec<usize>,
    },
    Tuple {
        constant: F128,
        blocks: Vec<BitTerms>,
    },
}
enum BitTerms {
    Word(Vec<usize>),
    Small(Vec<(usize, F128)>),
    Weighted(Vec<usize>, crate::kernels::packed::BitColumnWeights),
}
impl Map {
    fn compile(channel: usize, constant: F128, terms: Vec<(usize, F128)>) -> Self {
        if (3..6).contains(&channel) {
            return Self::Boolean {
                constant: constant == F128::ONE,
                columns: terms.into_iter().map(|(x, _)| x).collect(),
            };
        }
        if terms.is_empty() {
            return Self::Constant(constant);
        }
        let blocks = terms
            .chunks(64)
            .map(|terms| {
                if terms.len() <= 4 {
                    return BitTerms::Small(terms.to_vec());
                }
                let columns = terms.iter().map(|&(x, _)| x).collect();
                if terms
                    .iter()
                    .enumerate()
                    .all(|(j, &(_, w))| w == F128::from(F64(1 << j)))
                {
                    return BitTerms::Word(columns);
                }
                let weights: [F128; 64] =
                    std::array::from_fn(|i| terms.get(i).map_or(F128::ZERO, |(_, w)| *w));
                BitTerms::Weighted(
                    columns,
                    crate::kernels::packed::BitColumnWeights::new(&weights),
                )
            })
            .collect();
        Self::Tuple { constant, blocks }
    }
    fn apply(&self, p: &Part, first: usize, n: usize) -> Values {
        // Work chunks start on packed-word boundaries. Only the last can
        // include a partial word. An absent source column is identically zero.
        let bits = |x| {
            let col = p.bits(x);
            col.get(first / 64..first / 64 + n.div_ceil(64))
                .unwrap_or_default()
        };
        match self {
            Self::Constant(v) => Values::Constant(*v),
            Self::Boolean { constant, columns } => {
                let mut out = vec![if *constant { u64::MAX } else { 0 }; n.div_ceil(64)];
                for &x in columns {
                    for (a, &b) in out.iter_mut().zip(bits(x)) {
                        *a ^= b;
                    }
                }
                if !n.is_multiple_of(64) {
                    *out.last_mut().unwrap() &= (1 << (n % 64)) - 1;
                }
                Values::Bits(out)
            }
            Self::Tuple { constant, blocks } => {
                let mut out = vec![*constant; n];
                for block in blocks {
                    let columns = match block {
                        BitTerms::Small(terms) => {
                            for &(x, w) in terms {
                                for (j, &mask) in bits(x).iter().enumerate() {
                                    let mut mask = mask;
                                    while mask != 0 {
                                        out[64 * j + mask.trailing_zeros() as usize] += w;
                                        mask &= mask - 1;
                                    }
                                }
                            }
                            continue;
                        }
                        BitTerms::Word(c) | BitTerms::Weighted(c, _) => c,
                    };
                    let src = columns.iter().map(|&x| bits(x)).collect::<Vec<_>>();
                    for (j, dst) in out.chunks_mut(64).enumerate() {
                        let mut packed = [0; 64];
                        for (v, c) in packed.iter_mut().zip(&src) {
                            *v = c.get(j).copied().unwrap_or(0);
                        }
                        if let BitTerms::Weighted(_, fold) = block {
                            for (d, v) in dst.iter_mut().zip(fold.fold(&packed)) {
                                *d += v;
                            }
                        } else {
                            donor::__generic::transpose64(&mut packed);
                            for (d, v) in dst.iter_mut().zip(packed) {
                                *d += F128::from(F64(v));
                            }
                        }
                    }
                }
                Values::Fields(out)
            }
        }
    }
}
pub(in crate::verifier) struct PreparedMaps {
    components: Vec<[Vec<Map>; 8]>,
    plans: Vec<Option<words::Plans>>,
}
impl PreparedMaps {
    fn new(key: &Verifier, full_wg2: bool) -> Self {
        type Terms = (F128, Vec<(usize, F128)>);
        let mut rows: Vec<[Vec<Terms>; 8]> = key
            .program()
            .components
            .iter()
            .map(|_| std::array::from_fn(|_| vec![]))
            .collect();
        // Witness images are per component and instance, separate from T's
        // point and projected products. Generated WG2 images skip this work.
        let fixed = crate::verifier::matrix::fixed_entries(key.program());
        let tensor = if full_wg2 {
            &[][..]
        } else {
            &key.program().tensor[..]
        };
        for e in tensor.iter().chain(&fixed) {
            let ch = &mut rows[e.component as usize][e.channel as usize];
            let j = e.row as usize;
            if ch.len() <= j {
                ch.resize_with(j + 1, Default::default);
            }
            let v = native(e.value());
            if v != F128::ZERO {
                if let Some(x) = e.column {
                    ch[j].1.push((x as usize, v));
                } else {
                    ch[j].0 += v;
                }
            }
        }
        let components = rows
            .into_iter()
            .map(|rows| {
                let mut rows = rows.into_iter();
                std::array::from_fn(|ch| {
                    rows.next()
                        .unwrap()
                        .into_iter()
                        .map(|(constant, terms)| Map::compile(ch, constant, terms))
                        .collect()
                })
            })
            .collect();
        Self {
            components,
            plans: if full_wg2 {
                (0..key.program().components.len()).map(|_| None).collect()
            } else {
                words::compile(key.program())
            },
        }
    }
}
impl PreparedMaps {
    pub(super) fn fingerprints(
        &self,
        c: usize,
        channel: usize,
        row: usize,
        p: &Part,
        gamma: &[F128],
        beta: F128,
        first: usize,
        out: &mut [F128],
    ) {
        let rows = self.components[c][channel].get(row..).unwrap_or_default();
        let mut constant = beta;
        let mut words = Vec::new();
        let mut fields = Vec::new();
        for (map, &g) in rows.iter().zip(gamma) {
            match map {
                Map::Constant(v) => constant += g * *v,
                Map::Tuple {
                    constant: v,
                    blocks,
                } if blocks.iter().all(|b| matches!(b, BitTerms::Word(_))) => {
                    constant += g * *v;
                    for block in blocks {
                        let BitTerms::Word(columns) = block else {
                            unreachable!()
                        };
                        words.push((
                            F128x8::splat(g),
                            columns.iter().map(|&x| p.bits(x)).collect::<Vec<_>>(),
                        ));
                    }
                }
                _ => {
                    let Values::Fields(v) = map.apply(p, first, out.len()) else {
                        unreachable!("tuple coordinate must be a field map")
                    };
                    fields.push((F128x8::splat(g), v));
                }
            }
        }
        // Each transposition produces 64 base-field words. Consume them here
        // and reduce the mixed products once per fingerprint, as in LeanVM's
        // leaf builder. Extension-valued maps keep their full coefficients.
        if words.is_empty() && fields.is_empty() {
            out.fill(constant);
            return;
        }
        const INSTANCES: usize = 512;
        for (job, dst) in out.chunks_mut(INSTANCES).enumerate() {
            let start = job * INSTANCES;
            let mut acc = [Prod8::ZERO; INSTANCES / 8];
            let sums = &mut acc[..dst.len().div_ceil(8)];
            for (g, columns) in &words {
                for (b, group) in sums.chunks_mut(8).enumerate() {
                    let mut packed = [0; 64];
                    for (dst, col) in packed.iter_mut().zip(columns) {
                        *dst = col.get((first + start) / 64 + b).copied().unwrap_or(0);
                    }
                    donor::__generic::transpose64(&mut packed);
                    for (sum, v) in group.iter_mut().zip(packed.as_chunks::<8>().0) {
                        *sum ^= g.mul_base_unreduced(F64x8::from_array(&v.map(F64)));
                    }
                }
            }
            for (g, row) in &fields {
                let (full, tail) = row[start..][..dst.len()].as_chunks::<8>();
                for (sum, v) in sums.iter_mut().zip(full) {
                    *sum ^= g.mul_unreduced(F128x8::from_array(v));
                }
                if !tail.is_empty() {
                    let mut v = [F128::ZERO; 8];
                    v[..tail.len()].copy_from_slice(tail);
                    sums[full.len()] ^= g.mul_unreduced(F128x8::from_array(&v));
                }
            }
            for (d, sum) in dst.chunks_mut(8).zip(sums) {
                let v = F128x8::splat(constant) + sum.reduce_lanes();
                d.copy_from_slice(&v.to_array()[..d.len()]);
            }
        }
    }
}
pub(super) fn scatter<'a>(
    s: &Shape<'a>,
    source: &[u64],
    wg2: Option<&[generated::Generated<'a>]>,
) -> (Vec<Part<'a>>, &'a PreparedMaps) {
    // A complete WG2 batch supplies every ordinary gate and tuple.
    // Cache its fixed-port plan separately so the same key can later
    // accept a compact witness without any generated images.
    let full_wg2 = wg2.is_some();
    let maps = s.key.maps[usize::from(full_wg2)].get_or_init(|| PreparedMaps::new(s.key, full_wg2));
    let mut width = vec![0; s.program.components.len()];
    let mut tiles = vec![vec![]; width.len()];
    for tile in &s.header.tiles {
        let x = tile.local.offset as usize + (1 << tile.local.free_bits);
        let i = tile.component as usize;
        width[i] = width[i].max(x);
        tiles[i].push(tile);
    }
    let mut parts = s
        .program
        .components
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let n = s.statement.counts[i] as usize;
            let packed = if let Some(w) = wg2.filter(|_| !c.custom()) {
                Some(Packed::Generated(
                    w[i].clone().index_witness(&tiles[i], source.len()),
                ))
            } else if c.mul256 {
                generated::Columns::new(&tiles[i], n, 16, source.len()).map(Packed::Mul256)
            } else if let Some(plan) = &maps.plans[i]
                && tiles[i].iter().all(|t| s.program.whole_word(t))
            {
                Some(Packed::Words(words::Words::new(
                    plan, &tiles[i], width[i], n, source,
                )))
            } else {
                None
            };
            Part {
                n,
                input: (0..if n == 0 || packed.is_some() {
                    0
                } else {
                    width[i]
                })
                    .map(|_| Vec::new())
                    .collect(),
                channels: std::array::from_fn(|j| {
                    if let Some(images) = &packed {
                        return match images {
                            Packed::Generated(g) if j < 3 && n != 0 => g.field_rows(j),
                            _ => vec![],
                        };
                    }
                    (0..if n == 0 {
                        0
                    } else {
                        maps.components[i][j].len()
                    })
                        .map(|_| Values::zero((3..6).contains(&j), 0))
                        .collect()
                }),
                packed,
            }
        })
        .collect::<Vec<_>>();
    // Group by destination columns so allocation and writes happen on the same
    // worker. Tiles with the same instance exponent may overlap and add by XOR.
    const COLUMNS: usize = 64;
    let mut groups: Vec<_> = width
        .iter()
        .map(|&w| vec![Vec::new(); w.div_ceil(COLUMNS)])
        .collect();
    for t in &s.header.tiles {
        let start = t.local.offset as usize;
        let end = start + (1usize << t.local.free_bits);
        for group in &mut groups[t.component as usize][start / COLUMNS..end.div_ceil(COLUMNS)] {
            group.push(t);
        }
    }
    let mut jobs = Vec::new();
    for (p, groups) in parts.iter_mut().zip(&groups) {
        for (g, (cols, tiles)) in p.input.chunks_mut(COLUMNS).zip(groups).enumerate() {
            jobs.push((g * COLUMNS, p.n, cols, tiles));
        }
    }
    parallel::chunks_mut(&mut jobs, 1, |_, job| {
        let (first, count, columns, tiles) = &mut job[0];
        // Materialize bit planes for the sparse maps once per 64x64 block.
        // A component may also have narrow or overlapping tiles. XOR those
        // into the same columns below before adding whole-word tiles.
        for (i, column) in columns.iter_mut().enumerate() {
            let x = *first + i;
            if tiles.is_empty() {
                continue;
            }
            column.resize(count.div_ceil(64), 0);
            let out = column;
            let mut seen = 0u64;
            for t in tiles.iter() {
                if s.program.whole_word(t) {
                    continue;
                }
                let start = t.local.offset as usize;
                if x < start || x - start >= 1 << t.local.free_bits {
                    continue;
                }
                let b = usize::from(t.instance_bits);
                let n = 1usize << b;
                let y = offset(*count as u64, b) as usize;
                let base = t.source_offset as usize;
                let j = base + n * (x - start);
                if n < 64 {
                    let w = source.get(j / 64).copied().unwrap_or_default();
                    out[y / 64] ^= ((w >> (j % 64)) & ((1u64 << n) - 1)) << (y % 64);
                    continue;
                }
                let src = source.get(j / 64..).unwrap_or_default();
                let len = src.len().min(n / 64);
                let dst = &mut out[y / 64..][..len];
                if seen & (1 << b) == 0 {
                    dst.copy_from_slice(&src[..len]);
                } else {
                    for (d, w) in dst.iter_mut().zip(src) {
                        *d ^= w;
                    }
                }
                seen |= 1 << b;
            }
        }
        for t in tiles.iter().filter(|t| s.program.whole_word(t)) {
            let b = usize::from(t.instance_bits);
            let n = 1usize << b;
            let y = offset(*count as u64, b) as usize;
            let word = (*first - t.local.offset as usize) / 64;
            let base = t.source_offset as usize / 64 + word * n;
            let src = source.get(base..).unwrap_or_default();
            for (block, words) in src[..n.min(src.len())].chunks(64).enumerate() {
                let mut planes = [0; 64];
                planes[..words.len()].copy_from_slice(words);
                donor::__generic::transpose64(&mut planes);
                for (column, bits) in columns.iter_mut().zip(planes) {
                    column[y / 64 + block] ^= bits << (y % 64);
                }
            }
        }
    });
    let jobs =
        maps.components
            .iter()
            .enumerate()
            .filter(|(c, _)| parts[*c].n != 0 && parts[*c].packed.is_none())
            .flat_map(|(c, chs)| {
                chs[..6].iter().enumerate().flat_map(move |(j, rows)| {
                    rows.iter().enumerate().map(move |(r, f)| (c, j, r, f))
                })
            })
            .collect::<Vec<_>>();
    let values = parallel::map_collect(jobs.len(), |i| {
        let (c, _, _, f) = jobs[i];
        f.apply(&parts[c], 0, parts[c].n)
    });
    for ((c, j, r, _), v) in jobs.into_iter().zip(values) {
        parts[c].channels[j][r] = v;
    }
    (parts, maps)
}
/// Factor instance equality into a shared 256-bit row lookup and one
/// multiplier per row. Each packed column is already in the donor's row order.
pub(super) struct InstanceProjection {
    low: BitFold,
    short: BitFold,
    high: Vec<F128>,
}
impl InstanceProjection {
    pub fn new(point: &[F128]) -> Self {
        let (low, high) = point.split_at(8.min(point.len()));
        let mut eq = eq_table(low);
        eq.resize(256, F128::ZERO);
        Self {
            low: BitFold::new(&eq),
            // Short tiles still carry every low-coordinate weight, including
            // the factors for the implicit zero extension up to 256 rows.
            short: BitFold::new(&eq[..64]),
            high: eq_table(high),
        }
    }

    // Project ordinary WG2 words only at opening time. Fold one 64 x 256
    // rectangle in cache instead of allocating a heap vector for every bit.
    pub(super) fn frames(
        &self,
        n: usize,
        width: usize,
        read: impl Fn(usize, usize) -> u64 + Sync,
    ) -> Vec<F128> {
        self.frame_blocks(n, width, |_, word| {
            let read = &read;
            move |i| read(i, word)
        })
    }

    pub(super) fn frame_blocks<R: Fn(usize) -> u64>(
        &self,
        n: usize,
        width: usize,
        block: impl Fn(usize, usize) -> R + Sync,
    ) -> Vec<F128> {
        if n == 0 || width == 0 {
            return vec![];
        }
        // A narrow component can have many instances. Split those along the
        // high coordinates too, then add the contributions for each word.
        const BLOCKS: usize = 32;
        let blocks = n.div_ceil(256);
        let jobs = blocks.div_ceil(BLOCKS);
        // Each worker writes one complete 64-bit projection. Flatten the
        // arrays in place so the dispatcher never zeroes the output first.
        let mut out = parallel::map_collect(jobs * width, |job| {
            let word = job % width;
            let start = job / width * BLOCKS;
            let mut sums = [Prod8::ZERO; BLOCK / 8];
            for i in start..(start + BLOCKS).min(blocks) {
                let read = block(i * 256, word);
                let count = (n - i * 256).min(256);
                // Gather eight frames per byte column. The bit transpose puts
                // bit b of those eight words in col[b], ready for BitFold.
                let mut columns = [[0u8; 64]; 32];
                let mut nonzero = 0u64;
                for (j, col) in columns.iter_mut().take(count.div_ceil(8)).enumerate() {
                    let first = i * 256 + 8 * j;
                    let mut values = [0u8; 64];
                    for (k, bytes) in values
                        .as_chunks_mut::<8>()
                        .0
                        .iter_mut()
                        .take(n - first)
                        .enumerate()
                    {
                        let v = read(first + k);
                        nonzero |= v;
                        *bytes = v.to_le_bytes();
                    }
                    primitives::bits::bit_transpose_64bytes(&values, col);
                }
                if nonzero == 0 {
                    continue;
                }
                let mut partial = [F128::ZERO; BLOCK];
                if count <= 64 {
                    self.short
                        .fold_columns::<8>(columns.first_chunk().unwrap(), &mut partial);
                } else {
                    self.low.fold_columns(&columns, &mut partial);
                }
                let weight = F128x8::splat(self.high[i]);
                for (sum, lanes) in sums.iter_mut().zip(partial.as_chunks::<8>().0) {
                    *sum ^= weight.mul_unreduced(F128x8::from_array(lanes));
                }
            }
            sums.map(|sum| sum.reduce_lanes().to_array())
        })
        .into_flattened()
        .into_flattened();
        let (first, rest) = out.split_at_mut(64 * width);
        for group in rest.chunks_exact(first.len()) {
            for (dst, &v) in first.iter_mut().zip(group) {
                *dst += v;
            }
        }
        out.truncate(64 * width);
        out
    }

    fn column(&self, words: &[u64]) -> F128 {
        let mut result = F128::ZERO;
        for (i, group) in words.chunks(4 * BLOCK).enumerate() {
            let n = group.len().div_ceil(4);
            let mut partial = [F128::ZERO; BLOCK];
            #[cfg(target_endian = "little")]
            if group.len().is_multiple_of(4) {
                let rows: &[[u8; 32]] = primitives::cast_slice(group);
                self.low.fold_block(rows, &mut partial);
                result += poly::dot(&self.high[i * BLOCK..], &partial[..n]);
                continue;
            }
            let mut rows = [[0; 32]; BLOCK];
            for (dst, words) in rows.iter_mut().zip(group.chunks(4)) {
                Self::copy_words(dst, words);
            }
            self.low.fold_block(&rows[..n], &mut partial);
            result += poly::dot(&self.high[i * BLOCK..], &partial[..n]);
        }
        result
    }

    fn copy_words(dst: &mut [u8; 32], words: &[u64]) {
        for (dst, w) in dst.as_chunks_mut::<8>().0.iter_mut().zip(words) {
            *dst = w.to_le_bytes();
        }
    }

    fn columns(&self, cols: &[Column], n: usize) -> Vec<F128> {
        if n > 256 {
            return parallel::map_collect(cols.len(), |j| self.column(&cols[j]));
        }
        // A short column fits in one row. Fill the donor block with neighboring
        // columns and apply their common high-coordinate weight once per output.
        let mut out = vec![F128::ZERO; cols.len()];
        parallel::chunks_mut(&mut out, BLOCK, |i, dst| {
            let mut rows = [[0; 32]; BLOCK];
            for (row, col) in rows.iter_mut().zip(&cols[i * BLOCK..][..dst.len()]) {
                Self::copy_words(row, col);
            }
            let mut v = [F128::ZERO; BLOCK];
            self.low.fold_block(&rows[..dst.len()], &mut v);
            for (dst, v) in dst.iter_mut().zip(v) {
                *dst = self.high[0] * v;
            }
        });
        out
    }
}
impl Part<'_> {
    fn bits(&self, x: usize) -> &[u64] {
        self.input.get(x).map_or(&[], Vec::as_slice)
    }

    pub fn bit_projections(
        &self,
        start: usize,
        width: usize,
        map: &InstanceProjection,
    ) -> Vec<F128> {
        let cols = self.input.get(start..).unwrap_or_default();
        map.columns(&cols[..cols.len().min(width)], self.n)
    }
    pub fn projections(&self, map: &InstanceProjection, stack: &[F64]) -> Vec<F128> {
        if let Some(input) = &self.packed {
            return match input {
                Packed::Generated(g) => g.projections(map, stack),
                Packed::Mul256(cols) => cols.projections(self.n, 16, map, stack),
                Packed::Words(w) => map.frames(self.n, w.columns.len(), |i, j| w.columns[j][i]),
            };
        }
        map.columns(&self.input, self.n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamed_fingerprints_match_the_affine_maps() {
        let terms: [Vec<(usize, F128)>; 4] = [
            (0..70)
                .map(|j| (91 - j, F128::from(F64(1 << (j % 64)))))
                .collect(),
            (0..61)
                .map(|j| (3 * j, F128::new(13 + j as u64, 29)))
                .collect(),
            vec![(2, F128::ONE), (6, F128::new(1, 9))],
            vec![],
        ];
        let constants = [F128::new(3, 7), F128::ZERO, F128::ONE, F128::new(99, 5)];
        let gamma = [
            F128::new(8, 1),
            F128::new(3, 6),
            F128::new(2, 7),
            F128::new(3, 11),
        ];
        let beta = F128::new(15, 4);
        let word =
            |x: usize, j: usize| ((x * 13 + j * 19 + 37) as u64).wrapping_mul(0x513fcb82c2b4715d);
        for n in [1usize, 63, 65, 511, 513, 1025] {
            let component = std::array::from_fn(|ch| {
                if ch == 6 {
                    (0..4)
                        .map(|j| Map::compile(ch, constants[j], terms[j].clone()))
                        .collect()
                } else {
                    vec![]
                }
            });
            let maps = PreparedMaps {
                components: vec![component],
                plans: vec![None],
            };
            // Some referenced columns lie beyond the written local prefix.
            let input = (0..80)
                .map(|x| {
                    (0..n.div_ceil(64))
                        .map(|j| {
                            let live = (n - 64 * j).min(64);
                            word(x, j) & (u64::MAX >> (64 - live))
                        })
                        .collect()
                })
                .collect();
            let part = Part {
                packed: None,
                n,
                input,
                channels: Default::default(),
            };
            let mut values = vec![F128::ZERO; n];
            for (i, dst) in values.chunks_mut(512).enumerate() {
                maps.fingerprints(0, 6, 0, &part, &gamma, beta, 512 * i, dst);
            }
            for (i, v) in values.into_iter().enumerate() {
                let mut expected = beta;
                for j in 0..4 {
                    let mut coord = constants[j];
                    for &(x, w) in &terms[j] {
                        if x < 80 {
                            let k = word(x, i / 64) >> (i % 64) & 1;
                            coord += w.mul_base(F64(k));
                        }
                    }
                    expected += gamma[j] * coord;
                }
                assert_eq!(v, expected);
            }
        }
    }

    #[test]
    fn packed_words_match_individual_bit_projections() {
        let point: Vec<_> = (0..14).map(|i| F128::new(7 * i + 11, 9 * i + 37)).collect();
        let map = InstanceProjection::new(&point);
        let eq = eq_table(&point);
        for n in [0usize, 7, 8, 9, 63, 64, 65, 255, 256, 257, 320, 321, 8193] {
            let read = |i: usize, word: usize| match word {
                0 => (i as u64 + 1).wrapping_mul(0x5eabf140965abe39),
                1 if i / 256 == 0 => 0,
                1 => 1 << (i % 64),
                _ => 0,
            };
            let got = map.frames(n, 3, read);
            let mut expected = vec![F128::ZERO; if n == 0 { 0 } else { 3 * 64 }];
            for (i, &weight) in eq.iter().take(n).enumerate() {
                for (j, value) in expected.iter_mut().enumerate() {
                    if read(i, j / 64) >> (j % 64) & 1 != 0 {
                        *value += weight;
                    }
                }
            }
            assert_eq!(got, expected, "n={n}");
        }
    }

    #[test]
    fn factored_instance_projections_keep_the_high_weight_and_partial_rows() {
        let point: Vec<_> = (0..15).map(|i| F128::new(7 * i + 11, 9 * i + 37)).collect();
        for (n, dimensions) in [
            (1, 0),
            (3, 2),
            (17, 12),
            (97, 7),
            (256, 8),
            (257, 11),
            (1025, 11),
            (16401, 15),
        ] {
            let point = &point[..dimensions];
            let eq = eq_table(point);
            let map = InstanceProjection::new(point);
            let cols: Vec<_> = (0..5)
                .map(|j| {
                    let mut v: Vec<_> = (0..usize::div_ceil(n, 64))
                        .map(|i| ((71 * i + 13 * j + 3) as u64).wrapping_mul(0xabec8319f5175673))
                        .collect();
                    if n % 64 != 0 {
                        *v.last_mut().unwrap() &= (1 << (n % 64)) - 1;
                    }
                    v
                })
                .collect();
            let expected: Vec<_> = cols
                .iter()
                .map(|col| {
                    let v = col;
                    (0..n)
                        .filter(|&i| v[i / 64] >> (i % 64) & 1 != 0)
                        .map(|i| eq[i])
                        .sum::<F128>()
                })
                .collect();
            assert_eq!(map.columns(&cols, n), expected);
            let packed = map.frames(n, 1, |i, _| {
                cols.iter().enumerate().fold(0, |word, (j, col)| {
                    let v = col;
                    word | ((v[i / 64] >> (i % 64)) & 1) << j
                })
            });
            assert_eq!(packed[..5], expected);
            assert!(packed[5..].iter().all(|&v| v == F128::ZERO));
        }
    }
}
