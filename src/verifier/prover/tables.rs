//! Native/bit scatter with instance-low columns. Only actual local prefixes
//! and actual instances are stored, including in heterogeneous programs.
use super::*;
use crate::verifier::shape::offset;
use primitives::bit_fold::{BLOCK, BitFold};
use primitives::field::{F64x8, F128x8, Prod8};
mod word_input;
mod native_words;
use word_input::WordInput;
mod word_affine;
#[derive(Clone, Debug)]
pub(super) enum Column {
    Bits(Vec<u64>),
    Words(Vec<F64>),
}
impl Column {
    pub fn new(view: View, n: usize) -> Self {
        match view {
            View::Bit => Self::Bits(vec![0; n.div_ceil(64)]),
            View::Word => Self::Words(vec![F64::ZERO; n]),
        }
    }
}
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
pub(super) struct Part {
    pub n: usize,
    pub input: Vec<Column>,
    pub word_input: Option<WordInput>,
    pub channels: [Vec<Values>; 6],
    /// Component-local Boolean ABC words. Present only for Rs64Component;
    /// that profile never allocates the instance-packed Boolean channels.
    pub component_packs: Option<Vec<ComponentPack>>,
}
pub(super) struct ComponentPack {
    pub row: usize,
    pub words: [Vec<u64>; 3],
}
enum Map {
    Mixed(Box<Map>, Box<Map>),
    Constant(F128),
    Boolean {
        constant: bool,
        columns: Vec<usize>,
    },
    Native {
        constant: F128,
        terms: Vec<(usize, F128)>,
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
    fn for_component(
        c: &super::super::Component,
        channel: usize,
        constant: F128,
        terms: Vec<(usize, F128)>,
    ) -> Self {
        let Some(prefix) = c.boolean_words else {
            return Self::compile(c.view, channel, constant, terms);
        };
        if (3..6).contains(&channel) {
            return Self::compile(View::Bit, channel, constant, terms);
        }
        let (bits, words): (Vec<_>, Vec<_>) = terms
            .into_iter()
            .partition(|(x, _)| *x < 64 * prefix as usize);
        if bits.is_empty() {
            return Self::compile(View::Word, channel, constant, words);
        }
        let bit = Self::compile(View::Bit, channel, constant, bits);
        if words.is_empty() {
            bit
        } else {
            Self::Mixed(
                Box::new(bit),
                Box::new(Self::compile(View::Word, channel, F128::ZERO, words)),
            )
        }
    }
    fn compile(view: View, channel: usize, constant: F128, terms: Vec<(usize, F128)>) -> Self {
        if (3..6).contains(&channel) {
            return Self::Boolean {
                constant: constant == F128::ONE,
                columns: terms.into_iter().map(|(x, _)| x).collect(),
            };
        }
        if terms.is_empty() {
            return Self::Constant(constant);
        }
        if view == View::Word {
            return Self::Native { constant, terms };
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
    fn apply_words(&self, input: &WordInput, first: usize, n: usize) -> Values {
        match self {
            Self::Constant(value) => Values::Constant(*value),
            Self::Mixed(a, b) => {
                let a = a.apply_words(input, first, n);
                let b = b.apply_words(input, first, n);
                Values::Fields((0..n).map(|i| a.field(i) + b.field(i)).collect())
            }
            Self::Native { constant, terms } => {
                let mut out = vec![*constant; n];
                for &(column, weight) in terms {
                    for (value, &word) in out.iter_mut().zip(input.native_column(column).iter().skip(first)) {
                        *value += weight.mul_base(F64(word));
                    }
                }
                Values::Fields(out)
            }
            Self::Tuple { constant, blocks } => {
                let mut out = vec![*constant; n];
                for block in blocks {
                    match block {
                        BitTerms::Small(terms) => {
                            for &(column, weight) in terms {
                                for (i, value) in out.iter_mut().enumerate() {
                                    if input.bit(column, first + i) { *value += weight; }
                                }
                            }
                        }
                        BitTerms::Word(columns) => {
                            let consecutive = columns.first().copied().filter(|&start| {
                                start % 64 + columns.len() <= 64
                                    && columns.iter().enumerate().all(|(i, &column)| column == start + i)
                            });
                            if let Some(start) = consecutive {
                                let mask = if columns.len() == 64 { u64::MAX } else { (1u64 << columns.len()) - 1 };
                                for (i, value) in out.iter_mut().enumerate() {
                                    let word = input.word(start / 64, first + i) >> (start % 64);
                                    *value += F128::from(F64(word & mask));
                                }
                            } else {
                                for (i, value) in out.iter_mut().enumerate() {
                                    let word = columns.iter().enumerate().fold(0, |word, (bit, &column)| {
                                        word | (u64::from(input.bit(column, first + i)) << bit)
                                    });
                                    *value += F128::from(F64(word));
                                }
                            }
                        }
                        BitTerms::Weighted(columns, fold) => {
                            // Recover the immutable linear map on an identity
                            // block; no witness bit-column table is constructed.
                            let weights = fold.fold(&std::array::from_fn(|i| 1u64 << i));
                            for (&column, weight) in columns.iter().zip(weights) {
                                for (i, value) in out.iter_mut().enumerate() {
                                    if input.bit(column, first + i) { *value += weight; }
                                }
                            }
                        }
                    }
                }
                Values::Fields(out)
            }
            Self::Boolean { .. } => unreachable!("native Boolean maps use word plans"),
        }
    }
    fn apply(&self, p: &Part, first: usize, n: usize) -> Values {
        if let Some(input) = &p.word_input { return self.apply_words(input, first, n); }
        // Work chunks start on packed-word boundaries. Only the last can
        // include a partial word. An absent source column is identically zero.
        let bits = |x| {
            let col = p.bits(x);
            col.get(first / 64..first / 64 + n.div_ceil(64))
                .unwrap_or_default()
        };
        match self {
            Self::Mixed(bits, words) => {
                let (Values::Fields(mut a), Values::Fields(b)) =
                    (bits.apply(p, first, n), words.apply(p, first, n))
                else {
                    unreachable!("mixed affine row")
                };
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                Values::Fields(a)
            }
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
            Self::Native { constant, terms } => {
                let mut out = vec![*constant; n];
                for &(x, w) in terms {
                    if let Some(Column::Words(col)) = p.input.get(x) {
                        for (a, &b) in out.iter_mut().zip(&col[first..first + n]) {
                            *a += w.mul_base(b);
                        }
                    }
                }
                Values::Fields(out)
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
    // Only immutable static maps are cached. Every component is independently
    // initialized from this key's validated, normalized support interval.
    components: Vec<std::sync::OnceLock<ComponentMaps>>,
}
pub(super) struct ComponentMaps {
    channels: [Vec<Map>; 8],
    word_boolean: Option<Vec<[word_affine::WordAffine; 3]>>,
}
impl ComponentMaps {
    fn from_channels(channels: [Vec<Map>; 8], word_native: bool) -> Self {
        let word_boolean = word_native.then(|| {
            let rows = channels[3..6].iter().map(Vec::len).max().unwrap();
            (0..rows.div_ceil(64)).map(|group| {
                std::array::from_fn(|operand| word_affine::WordAffine::compile(
                    (0..64).map(|lane| match channels[3 + operand].get(group * 64 + lane) {
                        Some(Map::Boolean { constant, columns }) => Some((*constant, columns.as_slice())),
                        _ => None,
                    }),
                ))
            }).collect()
        });
        Self { channels, word_boolean }
    }

    fn compile(component: &super::super::Component, entries: &[super::super::Entry], word_native: bool) -> Self {
        type Terms = (F128, Vec<(usize, F128)>);
        let mut rows: [Vec<Terms>; 8] = std::array::from_fn(|_| vec![]);
        for entry in entries {
            let channel = &mut rows[entry.channel as usize];
            let row = entry.row as usize;
            if channel.len() <= row { channel.resize_with(row + 1, Default::default); }
            let value = native(entry.value());
            if value != F128::ZERO {
                if let Some(column) = entry.column { channel[row].1.push((column as usize, value)); }
                else { channel[row].0 += value; }
            }
        }
        let mut rows = rows.into_iter();
        let channels = std::array::from_fn(|channel| rows.next().unwrap().into_iter()
            .map(|(constant, terms)| Map::for_component(component, channel, constant, terms)).collect());
        Self::from_channels(channels, word_native)
    }
}
impl PreparedMaps {
    pub(super) fn new(key: &Verifier) -> Self {
        Self { components: (0..key.program.components.len()).map(|_| std::sync::OnceLock::new()).collect() }
    }
    pub(super) fn component(&self, key: &Verifier, component: usize) -> &ComponentMaps {
        self.components[component].get_or_init(|| {
            let _setup = tracing::info_span!("Component static map preparation", component).entered();
            // No dispatch or witness/challenge values occur in map compilation.
            ComponentMaps::compile(&key.program.components[component], key.prover_support().component(component),
                key.program.profile.boolean.word_native())
        })
    }
    #[cfg(test)]
    fn eager(key: &Verifier) -> Self {
        type Terms = (F128, Vec<(usize, F128)>);
        let mut rows: Vec<[Vec<Terms>; 8]> = key
            .program
            .components
            .iter()
            .map(|_| std::array::from_fn(|_| vec![]))
            .collect();
        for e in key.entries() {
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
        let components: Vec<[Vec<Map>; 8]> = rows
            .into_iter()
            .zip(&key.program.components)
            .map(|(rows, c)| {
                let mut rows = rows.into_iter();
                std::array::from_fn(|ch| {
                    rows.next()
                        .unwrap()
                        .into_iter()
                        .map(|(constant, terms)| Map::for_component(c, ch, constant, terms))
                        .collect()
                })
            })
            .collect();
        Self { components: components.into_iter().map(|channels| std::sync::OnceLock::from(
            ComponentMaps::from_channels(channels, key.program.profile.boolean.word_native())
        )).collect() }
    }
}
impl ComponentMaps {
    /// Construct the final row-packed ABC words directly from raw native
    /// witness words. `read` selects a whole source word for one invocation.
    pub(super) fn word_boolean_pack(
        &self,
        first_row: usize,
        first_instance: usize,
        destination: &mut [&mut [u64]; 3],
        read: impl Fn(usize, usize) -> u64,
    ) {
        debug_assert!(first_row.is_multiple_of(64));
        let Some(plans) = self.word_boolean.as_ref().and_then(|rows| rows.get(first_row / 64)) else {
            for words in destination { words.fill(0); }
            return;
        };
        for instance in 0..destination[0].len() {
            for operand in 0..3 {
                destination[operand][instance] = plans[operand]
                    .evaluate(|word| read(word, first_instance + instance));
            }
        }
    }

    pub(super) fn word_boolean_pack_columns<'a>(
        &self,
        first_row: usize,
        first_instance: usize,
        destination: &mut [&mut [u64]; 3],
        read: impl Fn(usize) -> &'a [u64],
    ) {
        debug_assert!(first_row.is_multiple_of(64));
        let Some(plans) = self.word_boolean.as_ref().and_then(|rows| rows.get(first_row / 64)) else {
            for words in destination { words.fill(0); }
            return;
        };
        for operand in 0..3 {
            plans[operand].evaluate_column(destination[operand], first_instance, &read);
        }
    }

    pub(super) fn word_boolean_statistics(&self) -> (usize, usize, usize) {
        self.word_boolean.iter().flatten().flatten().fold((0, 0, 0), |sum, plan| {
            let statistics = plan.statistics();
            (sum.0 + statistics.source_words, sum.1 + statistics.shift_masks,
                sum.2 + statistics.broadcasts)
        })
    }

    /// Evaluate 64 local Boolean rows directly into up to 64 instance words.
    /// Only this cache-local scratch matrix changes orientation; there is no
    /// materialized instance-packed ABC table or later conversion pass.
    fn boolean_pack(
        &self,
        input: &[Column],
        first_row: usize,
        first_instance: usize,
        destination: &mut [&mut [u64]; 3],
    ) {
        let live = destination[0].len();
        let mask = if live == 64 { u64::MAX } else { (1u64 << live) - 1 };
        for operand in 0..3 {
            let mut bits = [0u64; 64];
            for (local, word) in bits.iter_mut().enumerate() {
                let Some(Map::Boolean { constant, columns }) =
                    self.channels[3 + operand].get(first_row + local)
                else { continue; };
                let mut value = if *constant { mask } else { 0 };
                for &column in columns {
                    match input.get(column) {
                        Some(Column::Bits(words)) => {
                            value ^= words.get(first_instance / 64).copied().unwrap_or(0);
                        }
                        None => {}
                        _ => unreachable!("Boolean affine map on native input"),
                    }
                }
                *word = value & mask;
            }
            // Zero residual groups, including valid linear shifts, require
            // no transpose or output writes. Destinations start at zero.
            if bits.iter().all(|&word| word == 0) { continue; }
            donor::__generic::transpose64(&mut bits);
            destination[operand].copy_from_slice(&bits[..live]);
        }
    }

    /// Contiguous affine XORs in at most 64 rows by 64 packed source words:
    /// 4,096 visits and 32 KiB of scratch, transposed in local 64-by-64 tiles.
    fn boolean_pack_batched(
        &self,
        input: &[Column],
        first_row: usize,
        first_instance: usize,
        destination: &mut [&mut [u64]; 3],
        scratch: &mut Vec<u64>,
    ) {
        let live = destination[0].len();
        debug_assert!(live <= 4096 && first_instance.is_multiple_of(64));
        debug_assert!(destination.iter().all(|operand| operand.len() == live));
        if live <= 64 {
            self.boolean_pack(input, first_row, first_instance, destination);
            return;
        }
        let blocks = live.div_ceil(64);
        let first_block = first_instance / 64;
        scratch.resize(64 * blocks, 0);
        for operand in 0..3 {
            for (local, values) in scratch.chunks_exact_mut(blocks).enumerate() {
                let Some(Map::Boolean { constant, columns }) =
                    self.channels[3 + operand].get(first_row + local)
                else {
                    values.fill(0);
                    continue;
                };
                values.fill(if *constant { u64::MAX } else { 0 });
                for &column in columns {
                    match input.get(column) {
                        Some(Column::Bits(words)) => {
                            let source = words.get(first_block..).unwrap_or_default();
                            for (value, &word) in values.iter_mut().zip(source) { *value ^= word; }
                        }
                        None => {}
                        _ => unreachable!("Boolean affine map on native input"),
                    }
                }
                if !live.is_multiple_of(64) {
                    values[blocks - 1] &= (1u64 << (live % 64)) - 1;
                }
            }
            for block in 0..blocks {
                let mut bits = std::array::from_fn(|row| scratch[row * blocks + block]);
                if bits.iter().all(|&word| word == 0) { continue; }
                donor::__generic::transpose64(&mut bits);
                let first = block * 64;
                let end = (first + 64).min(live);
                destination[operand][first..end].copy_from_slice(&bits[..end - first]);
            }
        }
    }

    pub(super) fn fingerprints(
        &self,
        channel: usize,
        row: usize,
        p: &Part,
        gamma: &[F128],
        beta: F128,
        first: usize,
        out: &mut [F128],
    ) {
        let rows = self.channels[channel].get(row..).unwrap_or_default();
        if let Some(input) = &p.word_input {
            out.fill(beta);
            for (map, &weight) in rows.iter().zip(gamma) {
                let values = map.apply_words(input, first, out.len());
                for (i, value) in out.iter_mut().enumerate() { *value += weight * values.field(i); }
            }
            return;
        }
        let mut constant = beta;
        let mut words = Vec::new();
        let mut native = Vec::new();
        let mut fields = Vec::new();
        for (map, &g) in rows.iter().zip(gamma) {
            match map {
                Map::Constant(v) => constant += g * *v,
                Map::Native { constant: v, terms } => {
                    constant += g * *v;
                    for &(x, coefficient) in terms {
                        if let Some(Column::Words(col)) = p.input.get(x) {
                            let weight = if coefficient == F128::ONE {
                                g
                            } else {
                                g * coefficient
                            };
                            native.push((F128x8::splat(weight), &col[first..first + out.len()]));
                        }
                    }
                }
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
        if words.is_empty() && native.is_empty() && fields.is_empty() {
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
            for (g, col) in &native {
                let (full, tail) = col[start..][..dst.len()].as_chunks::<8>();
                for (sum, values) in sums.iter_mut().zip(full) {
                    *sum ^= g.mul_base_unreduced(F64x8::from_array(values));
                }
                if !tail.is_empty() {
                    let mut values = [F64::ZERO; 8];
                    values[..tail.len()].copy_from_slice(tail);
                    sums[full.len()] ^= g.mul_base_unreduced(F64x8::from_array(&values));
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
pub(super) fn scatter(s: &Shape, source: &[u64]) -> Vec<Part> {
    if s.program.profile.boolean.word_native() { return native_words::scatter(s, source); }
    let maps = s.key.maps.get_or_init(|| PreparedMaps::new(s.key));
    let component_packing = s.program.profile.boolean.component_rows();
    let mut width = vec![0; s.program.components.len()];
    for tile in &s.header.tiles {
        let x = tile.local.offset as usize + (1 << tile.local.free_bits);
        let i = tile.component as usize;
        width[i] = width[i].max(x);
    }
    let mut parts = s
        .program
        .components
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let n = s.statement.counts[i] as usize;
            Part {
                n,
                input: (0..if n == 0 { 0 } else { width[i] })
                    .map(|x| Column::new(c.view_at(x as u64), 0))
                    .collect(),
                channels: std::array::from_fn(|j| {
                    (0..if n == 0 || component_packing && j >= 3 {
                        0
                    } else {
                        maps.component(s.key, i).channels[j].len()
                    })
                        .map(|_| Values::zero((3..6).contains(&j), 0))
                        .collect()
                }),
                word_input: None,
                component_packs: component_packing.then(Vec::new),
            }
        })
        .collect::<Vec<_>>();
    // Group by destination columns so allocation and writes happen on the same
    // worker. Tiles with the same instance exponent may overlap and add by XOR.
    let input_scatter = tracing::info_span!("Tiled input column scatter").entered();
    const COLUMNS: usize = 32;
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
        for (i, column) in columns.iter_mut().enumerate() {
            let x = *first + i;
            let (out, bit): (&mut [u64], _) = match column {
                Column::Bits(bits) => {
                    if tiles.is_empty() {
                        continue;
                    }
                    bits.resize(count.div_ceil(64), 0);
                    (bits, true)
                }
                Column::Words(words) => {
                    words.resize(*count, F64::ZERO);
                    (primitives::cast_slice_mut(words), false)
                }
            };
            let mut seen = 0u64;
            for t in tiles.iter() {
                let start = t.local.offset as usize;
                if x < start || x - start >= 1 << t.local.free_bits {
                    continue;
                }
                let b = usize::from(t.instance_bits);
                let n = 1usize << b;
                let y = offset(*count as u64, b) as usize;
                let base = (t.source_offset as usize) >> (6 * usize::from(!bit));
                let j = base + n * (x - start);
                if bit && n < 64 {
                    let w = source.get(j / 64).copied().unwrap_or_default();
                    out[y / 64] ^= ((w >> (j % 64)) & ((1u64 << n) - 1)) << (y % 64);
                    continue;
                }
                let shift = 6 * usize::from(bit);
                let src = source.get(j >> shift..).unwrap_or_default();
                let len = src.len().min(n >> shift);
                let dst = &mut out[y >> shift..][..len];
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
    });
    drop(input_scatter);
    let native_maps = tracing::info_span!("Tiled affine channel maps",
        materialize_boolean = !component_packing).entered();
    let jobs =
        parts.iter()
            .enumerate()
            .filter(|(_, part)| part.n != 0)
            .flat_map(|(c, _)| {
                maps.component(s.key, c).channels[..if component_packing { 3 } else { 6 }].iter().enumerate().flat_map(move |(j, rows)| {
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
    drop(native_maps);
    if component_packing {
        tracing::info_span!("Component Boolean maps").in_scope(|| {
            let allocation = tracing::info_span!("Component Boolean packed allocation").entered();
            for (component, part) in parts.iter_mut().enumerate().filter(|(_, part)| part.n != 0) {
                let width = maps.component(s.key, component).channels[3..6]
                    .iter().map(Vec::len).max().unwrap();
                *part.component_packs.as_mut().unwrap() = (0..width.div_ceil(64)).map(|row| ComponentPack {
                    row,
                    words: std::array::from_fn(|_| vec![0; part.n]),
                }).collect();
            }
            drop(allocation);
            let mut jobs = Vec::new();
            for (component, part) in parts.iter_mut().enumerate().filter(|(_, part)| part.n != 0) {
                let component_maps = maps.component(s.key, component);
                let input = part.input.as_slice();
                for pack in part.component_packs.as_mut().unwrap() {
                    let first_row = pack.row * 64;
                    let [a, b, c] = &mut pack.words;
                    // Keep cold components on the original cache-local path.
                    // Long components amortize affine-map traversal across up
                    // to 64 consecutive packed source words.
                    let batch = if part.n >= 1024 { 4096 } else { 64 };
                    for (block, ((a, b), c)) in a.chunks_mut(batch)
                        .zip(b.chunks_mut(batch)).zip(c.chunks_mut(batch)).enumerate()
                    {
                        jobs.push((component_maps, input, first_row, block * batch, [a, b, c]));
                    }
                }
            }
            let affine = tracing::info_span!("Component Boolean affine XOR and local transpose",
                jobs = jobs.len() as u64, max_batch_instances = 4096u64,
                max_scratch_bytes_per_job = 32768u64).entered();
            let grain = if jobs.len() >= parallel::num_threads().saturating_mul(16) { 4 } else { 1 };
            parallel::chunks_mut(&mut jobs, grain, |_, jobs| {
                let mut scratch = Vec::new();
                for job in jobs {
                    let (maps, input, row, instance, destination) = job;
                    maps.boolean_pack_batched(input, *row, *instance, destination, &mut scratch);
                }
            });
            drop(affine);
            drop(jobs);
            let filter = tracing::info_span!("Component Boolean zero pack filter").entered();
            for part in &mut parts {
                part.component_packs.as_mut().unwrap().retain(|pack| {
                    pack.words.iter().any(|words| words.iter().any(|&word| word != 0))
                });
            }
            drop(filter);
        });
    }
    parts
}
/// Factor instance equality into a shared 256-bit row lookup and one
/// multiplier per row. Each packed column is already in the donor's row order.
pub(super) struct InstanceProjection {
    low: BitFold,
    high: Vec<F128>,
}
impl InstanceProjection {
    pub fn new(point: &[F128]) -> Self {
        let (low, high) = point.split_at(8.min(point.len()));
        let mut eq = eq_table(low);
        eq.resize(256, F128::ZERO);
        Self {
            low: BitFold::new(&eq),
            high: eq_table(high),
        }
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
        fn bits(col: &Column) -> &[u64] {
            match col {
                Column::Bits(v) => v,
                _ => unreachable!(),
            }
        }
        if n > 256 {
            return parallel::map_collect(cols.len(), |j| self.column(bits(&cols[j])));
        }
        // A short column fits in one row. Fill the donor block with neighboring
        // columns and apply their common high-coordinate weight once per output.
        let mut out = vec![F128::ZERO; cols.len()];
        parallel::chunks_mut(&mut out, BLOCK, |i, dst| {
            let mut rows = [[0; 32]; BLOCK];
            for (row, col) in rows.iter_mut().zip(&cols[i * BLOCK..][..dst.len()]) {
                Self::copy_words(row, bits(col));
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
impl Part {
    pub fn input_width(&self) -> usize {
        self.word_input.as_ref().map_or(self.input.len(), |input| input.source_columns)
    }
    fn bits(&self, x: usize) -> &[u64] {
        match self.input.get(x) {
            Some(Column::Bits(v)) => v,
            None => &[],
            _ => unreachable!("bit map on native input"),
        }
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
    pub fn projections(&self, eq: &[F128], map: &InstanceProjection, limit: usize) -> Vec<F128> {
        if let Some(input) = &self.word_input { return input.projections(eq, limit); }
        let columns = &self.input[..self.input.len().min(limit)];
        let split = columns.partition_point(|c| matches!(c, Column::Bits(_)));
        let mut out = map.columns(&columns[..split], self.n);
        out.extend(columns[split..].iter().map(|col| {
            let Column::Words(words) = col else {
                unreachable!("native frame suffix")
            };
            eq.iter()
                .zip(words)
                .map(|(&w, &x)| w.mul_base(x))
                .sum::<F128>()
        }));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_same_map(left: &Map, right: &Map) {
        match (left, right) {
            (Map::Mixed(a, b), Map::Mixed(c, d)) => { assert_same_map(a, c); assert_same_map(b, d); },
            (Map::Constant(a), Map::Constant(b)) => assert_eq!(a, b),
            (Map::Boolean { constant: a, columns: b }, Map::Boolean { constant: c, columns: d }) => {
                assert_eq!(a, c); assert_eq!(b, d);
            },
            (Map::Native { constant: a, terms: b }, Map::Native { constant: c, terms: d }) => {
                assert_eq!(a, c); assert_eq!(b, d);
            },
            (Map::Tuple { constant: a, blocks: b }, Map::Tuple { constant: c, blocks: d }) => {
                assert_eq!(a, c); assert_eq!(b.len(), d.len());
                for (left, right) in b.iter().zip(d) {
                    match (left, right) {
                        (BitTerms::Word(a), BitTerms::Word(b)) => assert_eq!(a, b),
                        (BitTerms::Small(a), BitTerms::Small(b)) => assert_eq!(a, b),
                        (BitTerms::Weighted(a, x), BitTerms::Weighted(b, y)) => {
                            assert_eq!(a, b);
                            // A diagonal packed input recovers all 64 static weights.
                            let basis = std::array::from_fn(|i| 1u64 << i);
                            assert_eq!(x.fold(&basis), y.fold(&basis));
                        },
                        _ => panic!("different static tuple map kind"),
                    }
                }
            },
            _ => panic!("different static map kind"),
        }
    }
    fn assert_same_component(left: &ComponentMaps, right: &ComponentMaps) {
        for (a, b) in left.channels.iter().zip(&right.channels) {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) { assert_same_map(a, b); }
        }
    }
    fn assert_same_part(a: &Part, b: &Part) {
        assert_eq!(a.n, b.n); assert_eq!(a.input.len(), b.input.len());
        for (a, b) in a.input.iter().zip(&b.input) {
            match (a, b) {
                (Column::Bits(a), Column::Bits(b)) => assert_eq!(a, b),
                (Column::Words(a), Column::Words(b)) => assert_eq!(a, b),
                _ => panic!("different source column kind"),
            }
        }
        for (a, b) in a.channels.iter().zip(&b.channels) {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) {
                match (a, b) {
                    (Values::Constant(a), Values::Constant(b)) => assert_eq!(a, b),
                    (Values::Bits(a), Values::Bits(b)) => assert_eq!(a, b),
                    (Values::Fields(a), Values::Fields(b)) => assert_eq!(a, b),
                    _ => panic!("different evaluated map kind"),
                }
            }
        }
    }
    fn map_test_key() -> Verifier {
        let components = [(View::Bit, None), (View::Word, None), (View::Bit, Some(1)), (View::Bit, None)]
            .map(|(view, boolean_words)| Component { view, boolean_words, keccak: false, mul256: false, slots: [2, 2] }).to_vec();
        let mut entries = Vec::new();
        for component in 0..3 {
            for channel in super::super::super::shape::CHANNELS {
                if component == 1 && (3..6).contains(&(channel as usize)) { continue; }
                for row in 0..4 {
                    let boolean = (3..6).contains(&(channel as usize));
                    entries.push(Entry { channel, row, component, column: None,
                        coefficient: if boolean { [1, 0] } else { [13 + row as u64, 7] } });
                    let columns = if boolean { 8 } else if row == 0 { 70 } else { 3 };
                    for column in 0..columns {
                        let coefficient = if boolean { [1, 0] } else if row == 0 { [1u64 << (column % 64), 0] }
                            else { [column as u64 + 3, row as u64 + 1] };
                        entries.push(Entry { channel, row, component, column: Some(column), coefficient });
                    }
                }
            }
        }
        // Normalization includes duplicate cancellation and the affine constant.
        entries.extend([entries[1], entries[1]]);
        Verifier::from_sparse(SparseProgram { profile: Profile::default(), entry: 0, input_bits: 7,
            output_bits: 4, tuple_words: 4, components, tensor: entries, subcircuits: vec![] }).unwrap()
    }
    #[test]
    fn lazy_maps_preserve_static_maps_scatter_fingerprints_and_changing_masks() {
        let key = map_test_key();
        let eager_key = Verifier::new(key.program().clone());
        eager_key.maps.set(PreparedMaps::eager(&eager_key)).unwrap_or_else(|_| unreachable!());
        let eager = eager_key.maps.get().unwrap();
        let lazy = PreparedMaps::new(&key);
        assert!(lazy.components.iter().all(|v| v.get().is_none()));
        let mut initialized = [false; 4];
        for component in [2, 0, 2, 3, 1, 0] {
            assert_same_component(lazy.component(&key, component), eager.component(&eager_key, component));
            initialized[component] = true;
            assert_eq!(lazy.components.iter().map(|v| v.get().is_some()).collect::<Vec<_>>(), initialized);
        }
        let encoded = serde_json::to_vec(key.program()).unwrap();
        let id = key.program_id();
        let mut seen = [false; 4];
        for (probe, counts) in [[513usize, 0, 65, 0], [0, 63, 0, 1], [2, 1, 1, 0]].into_iter().enumerate() {
            let frames: Vec<Vec<Vec<u64>>> = counts.iter().enumerate().map(|(component, &n)| {
                let width = if probe == 1 && component == 1 { 7 }
                    else if probe == 2 && component == 2 { 1 } else { [2, 80, 17, 0][component] };
                (0..n).map(|instance| (0..width).map(|word|
                    ((probe * 41 + instance * 19 + word * 7 + 13) as u64).wrapping_mul(0x9e3779b97f4a7c15)).collect()).collect()
            }).collect();
            let (header, words) = pack_frames(key.program(), &frames, vec![]).unwrap();
            let statement = Statement { counts: counts.map(|v| v as u32).to_vec(), public_input: vec![],
                initial_ram: vec![], final_ram: vec![], read_once: vec![], log_inv_rate: 1 };
            let std::ops::ControlFlow::Continue(shape) = Shape::new(&key, &statement, &header) else { panic!("test shape") };
            let std::ops::ControlFlow::Continue(old_shape) = Shape::new(&eager_key, &statement, &header) else { panic!("test shape") };
            let actual = scatter(&shape, &words); let expected = scatter(&old_shape, &words);
            let maps = key.maps.get().unwrap();
            for (component, (a, b)) in actual.iter().zip(&expected).enumerate() {
                assert_same_part(a, b); seen[component] |= counts[component] != 0;
                if counts[component] == 0 { continue; }
                for channel in [6, 7] {
                    for row in [0, 4, 8] {
                        let gamma = [F128::new(3, 7), F128::new(11, 13), F128::new(17, 23), F128::ONE];
                        let beta = F128::new(probe as u64 + 19, 29);
                        let mut left = vec![F128::ZERO; a.n]; let mut right = left.clone();
                        for (block, (left, right)) in left.chunks_mut(512).zip(right.chunks_mut(512)).enumerate() {
                            maps.component(&key, component).fingerprints(channel, row, a, &gamma, beta, block * 512, left);
                            eager.component(&eager_key, component).fingerprints(channel, row, b, &gamma, beta, block * 512, right);
                        }
                        assert_eq!(left, right);
                    }
                }
            }
            assert_eq!(maps.components.iter().map(|v| v.get().is_some()).collect::<Vec<_>>(), seen);
            assert_eq!(key.program_id(), id); assert_eq!(serde_json::to_vec(key.program()).unwrap(), encoded);
        }
        // First access from worker callbacks also initializes exactly one static
        // map per component, without nested dispatch or a scatter precondition.
        let cold = PreparedMaps::new(&key);
        parallel::map_collect(16, |job| { let c = job % 4;
            let maps = cold.component(&key, c);
            assert_same_component(maps, eager.component(&eager_key, c));
            let part = Part { n: 1, input: vec![], channels: Default::default(), word_input: None, component_packs: None };
            for channel in [6, 7] {
                let gamma = [F128::new(7, 13); 4]; let beta = F128::new(19, 23);
                let mut actual = [F128::ZERO]; let mut expected = actual;
                maps.fingerprints(channel, 0, &part, &gamma, beta, 0, &mut actual);
                eager.component(&eager_key, c).fingerprints(channel, 0, &part, &gamma, beta, 0, &mut expected);
                assert_eq!(actual, expected);
            }
        });
        let reloaded = Verifier::new(serde_json::from_slice(&encoded).unwrap());
        assert!(reloaded.maps.get().is_none()); assert!(reloaded.entries.get().is_none());
        let loaded = PreparedMaps::new(&reloaded);
        assert!(loaded.components.iter().all(|v| v.get().is_none()));
        parallel::map_collect(16, |job| {
            let c = job % 4;
            let maps = loaded.component(&reloaded, c);
            assert_same_component(maps, eager.component(&eager_key, c));
            let part = Part { n: 1, input: vec![], channels: Default::default(), word_input: None, component_packs: None };
            for channel in [6, 7] {
                let gamma = [F128::new(31, 37); 4]; let beta = F128::new(41, 43);
                let mut actual = [F128::ZERO]; let mut expected = actual;
                maps.fingerprints(channel, 0, &part, &gamma, beta, 0, &mut actual);
                eager.component(&eager_key, c).fingerprints(channel, 0, &part, &gamma, beta, 0, &mut expected);
                assert_eq!(actual, expected);
            }
        });
        assert!(reloaded.entries.get().is_some());
        assert!(loaded.components.iter().all(|v| v.get().is_some()));
        assert_eq!(reloaded.program_id(), id);
        eprintln!("reloaded_worker_first_access passed");
    }
    #[test]
    #[ignore = "explicit current-key map equivalence; requires RCS_MATRIX_SOURCE and RCS_MATRIX_STATEMENT"]
    fn lazy_maps_full_key_match_eager_normalized_support() {
        let source = std::fs::read_to_string(std::env::var("RCS_MATRIX_SOURCE").unwrap()).unwrap();
        let (model, _) = crate::programs::evm::circuit::compile(&source, 0).unwrap(); drop(source);
        let bridge = crate::programs::evm::message_proof::MessageProofBridge::new(model.source).unwrap();
        let key = Verifier::from_rcs(bridge.source(), Profile::default()).unwrap();
        let statement: Statement = serde_json::from_slice(&std::fs::read(std::env::var("RCS_MATRIX_STATEMENT").unwrap()).unwrap()).unwrap();
        let eager = PreparedMaps::eager(&key); let lazy = PreparedMaps::new(&key);
        assert!(lazy.components.iter().all(|v| v.get().is_none()));
        for (c, &count) in statement.counts.iter().enumerate() {
            if count != 0 { assert_same_component(lazy.component(&key, c), eager.component(&key, c)); }
        }
        let active = lazy.components.iter().filter(|v| v.get().is_some()).count();
        assert_eq!(active, statement.counts.iter().filter(|&&v| v != 0).count());
        for c in (0..key.program.components.len()).rev() { assert_same_component(lazy.component(&key, c), eager.component(&key, c)); }
        let report = serde_json::json!({"program_id":format!("{:?}",key.program_id()),"components":key.program.components.len(),
            "initial_prepared":0,"prepared_for_statement":active,"prepared_after_all_requests":lazy.components.iter().filter(|v| v.get().is_some()).count(),
            "exact_static_map_kinds_constants_columns_terms_and_weighted_basis":true,"scope":"Static-map oracle only; no proof or benchmark run."});
        eprintln!("{report}");
        if let Ok(path) = std::env::var("RCS_LAZY_MAP_REPORT") { std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap(); }
    }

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
            for view in [View::Bit, View::Word] {
                let component = std::array::from_fn(|ch| {
                    if ch == 6 {
                        (0..4)
                            .map(|j| Map::compile(view, ch, constants[j], terms[j].clone()))
                            .collect()
                    } else {
                        vec![]
                    }
                });
                let maps = ComponentMaps::from_channels(component, false);
                // Some referenced columns lie beyond the written local prefix.
                let input = (0..80)
                    .map(|x| match view {
                        View::Word => Column::Words((0..n).map(|j| F64(word(x, j))).collect()),
                        View::Bit => Column::Bits(
                            (0..n.div_ceil(64))
                                .map(|j| {
                                    let live = (n - 64 * j).min(64);
                                    word(x, j) & (u64::MAX >> (64 - live))
                                })
                                .collect(),
                        ),
                    })
                    .collect();
                let part = Part {
                    n,
                    input,
                    channels: Default::default(),
                    word_input: None, component_packs: None,
                };
                let mut values = vec![F128::ZERO; n];
                for (i, dst) in values.chunks_mut(512).enumerate() {
                    maps.fingerprints(6, 0, &part, &gamma, beta, 512 * i, dst);
                }
                for (i, v) in values.into_iter().enumerate() {
                    let mut expected = beta;
                    for j in 0..4 {
                        let mut coord = constants[j];
                        for &(x, w) in &terms[j] {
                            if x < 80 {
                                let k = match view {
                                    View::Word => word(x, i),
                                    View::Bit => word(x, i / 64) >> (i % 64) & 1,
                                };
                                coord += w.mul_base(F64(k));
                            }
                        }
                        expected += gamma[j] * coord;
                    }
                    assert_eq!(v, expected);
                }
            }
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
                    Column::Bits(v)
                })
                .collect();
            let expected: Vec<_> = cols
                .iter()
                .map(|col| {
                    let Column::Bits(v) = col else { unreachable!() };
                    (0..n)
                        .filter(|&i| v[i / 64] >> (i % 64) & 1 != 0)
                        .map(|i| eq[i])
                        .sum::<F128>()
                })
                .collect();
            assert_eq!(map.columns(&cols, n), expected);
        }
    }
}
