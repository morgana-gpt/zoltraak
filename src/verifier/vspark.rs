//! One matrix for all openings of the affine DSL's eight-channel program.
use super::{Channel, Component, Matrix, Profile, Program, ProgramMatrix, TemplateClaim};
use crate::{
    Digest, E, Result,
    dsl::build::{
        BuiltProgram, Image,
        vspark::{IMAGES, ProgramMatrices},
    },
    transcript::{ZERO, eq_index},
    vspark::{
        AffineMap, Dictionary, Matrix as Block, MatrixOpening, OpeningStats, Term,
        opening::{Builder, RowInputs},
    },
};
#[cfg(feature = "prover")]
use primitives::field::F128;
use std::ops::Range;
#[cfg(feature = "prover")]
mod dag;
mod identity;
#[cfg(feature = "generated-vspark")]
mod prepared;
#[cfg(feature = "prover")]
mod products;

// Give each worker exclusive ownership of a block of live output coordinates.
#[cfg(feature = "prover")]
const BLOCK: usize = 4096;

/// The key digest, both opening evaluators and the prover products all
/// consume the same dictionary and tensor windows.
pub struct VsparkMatrix {
    program: Program,
    digest: Digest,
    sizes: super::ProgramStats,
    point: MatrixOpening,
    fresh: MatrixOpening,
    #[cfg(feature = "prover")]
    products: products::Products,
    #[cfg(feature = "prover")]
    forward: dag::Images,
    #[cfg(feature = "prover")]
    transpose: dag::Images,
}

/// One interval in a physical image and its position in the logical tensor.
/// The output coefficient combines 2^basis physical bits per row.
struct Window<'a> {
    component: usize,
    channel: usize,
    basis: usize,
    map: &'a AffineMap,
    range: Range<usize>,
    target: usize,
}

impl Window<'_> {
    /// Physical positions of the nonzero affine bits in this slice.
    fn constant_bits(&self) -> impl Iterator<Item = usize> + '_ {
        (self.range.start / 64..self.range.end.div_ceil(64))
            .flat_map(|i| {
                let mut bits = self.map.constant()[i];
                std::iter::from_fn(move || {
                    if bits == 0 {
                        return None;
                    }
                    let pos = i * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    Some(pos)
                })
            })
            .filter(|pos| self.range.contains(pos))
    }
}

fn windows<'a>(built: &BuiltProgram, p: &Program, maps: &'a ProgramMatrices) -> Vec<Window<'a>> {
    let mut result = Vec::new();
    for (component, (src, m)) in built.components.iter().zip(&maps.components).enumerate() {
        for image in IMAGES {
            let map = m.map(image);
            let rows = maps.dictionary.get(map.matrix()).dimensions().0;
            if rows == 0 {
                continue;
            }
            let (channel, basis) = match image {
                Image::Boolean(j) => (Channel::BitA as usize + j, 0),
                Image::Field(j) => (Channel::A as usize + j, 7),
                Image::Left => (Channel::Left as usize, 6),
                Image::Right => (Channel::Right as usize, 6),
            };
            let mut add = |range, target| {
                result.push(Window {
                    component,
                    channel,
                    basis,
                    map,
                    range,
                    target,
                })
            };
            if basis == 6 && !p.components[component].custom() {
                // Physical tuple images are bit-tight. Each tensor slot
                // starts on a separate power-of-two word boundary.
                for (slot, (start, n)) in src.tuple_ranges(image).enumerate() {
                    add(start..start + n, slot << (p.words() + 6));
                }
            } else {
                add(0..rows, 0);
            }
        }
    }
    result
}

type Lowered = (Program, ProgramMatrices, super::ProgramStats);

impl VsparkMatrix {
    /// Choose 1..=16 bits per scalar opening table. The fold prover
    /// plans its own equality tables independently for each direction.
    pub fn new(built: &BuiltProgram, profile: Profile, chunk: usize) -> Result<Self> {
        Self::compile(built, chunk, Self::lower(built, profile)?)
    }

    #[cfg(feature = "prover")]
    pub(super) fn wg2_only(
        built: &BuiltProgram,
        profile: Profile,
        chunk: usize,
    ) -> Result<(Self, super::stats::ChannelSummary)> {
        let (mut program, maps, sizes) = Self::lower(built, profile)?;
        let channels =
            super::stats::count_channels(&sizes.components, &program.components, &program.tensor);
        // Lowering validated the complete tensor. Release it before building
        // the product plans and both opening evaluators from the dictionary.
        program.tensor = Vec::new();
        let matrix = Self::compile(built, chunk, (program, maps, sizes))?;
        Ok((matrix, channels))
    }

    fn lower(built: &BuiltProgram, profile: Profile) -> Result<Lowered> {
        let (program, mut maps, sizes) = built.lower_key(profile)?;
        for (i, c) in program
            .components
            .iter()
            .enumerate()
            .filter(|(_, c)| c.custom())
        {
            maps.components[i].right = fixed_port(&mut maps.dictionary, i, c);
        }
        let sizes = super::ProgramStats::new(sizes, &maps);
        Ok((program, maps, sizes))
    }

    fn compile(
        built: &BuiltProgram,
        chunk: usize,
        (program, maps, sizes): Lowered,
    ) -> Result<Self> {
        let w = windows(built, &program, &maps);
        let d = &maps.dictionary;
        #[cfg(feature = "prover")]
        let products = products::Products::new(&program, d, &w);
        Ok(Self {
            digest: identity::digest(d, &w),
            sizes,
            point: expression(&program, d, &w, chunk, false)?,
            fresh: expression(&program, d, &w, chunk, true)?,
            #[cfg(feature = "prover")]
            forward: dag::Images::build(&program, d, &w, &products.rows, false),
            #[cfg(feature = "prover")]
            transpose: dag::Images::build(&program, d, &w, &products.columns, true),
            #[cfg(feature = "prover")]
            products,
            program,
        })
    }

    pub fn stats(&self) -> OpeningStats {
        self.point.stats()
    }

    /// Equality table widths chosen for the forward and transposed fold products.
    #[cfg(feature = "prover")]
    pub fn product_chunk_bits(&self) -> (usize, usize) {
        (self.forward.chunk_bits(), self.transpose.chunk_bits())
    }
}
impl ProgramMatrix for VsparkMatrix {
    fn program(&self) -> &Program {
        &self.program
    }
    #[cfg(feature = "prover")]
    fn linear_layer_stats(&self) -> Option<super::LinearLayerStats> {
        Some(self.product_stats())
    }
    fn program_stats(&self) -> Option<&super::ProgramStats> {
        Some(&self.sizes)
    }
    fn matrix_digest(&self) -> Digest {
        self.digest
    }
    fn eval_fresh(&self, q: &TemplateClaim) -> Result<E> {
        let p = &self.program;
        q.validate(p)?;
        let o = &q.operands;
        let a = usize::from(p.output_bits);
        let mut inputs = o.native.clone();
        inputs.extend_from_slice(&o.boolean);
        inputs.resize(3 * a, ZERO);
        let slots = p.slots();
        let start = 2 * a + p.words();
        inputs[start..start + slots].copy_from_slice(&o.slot[..slots]);
        inputs.extend_from_slice(&q.u);
        let mut scales = o.scales;
        let pad = eq_index(&o.slot[slots..], 0);
        scales[6] *= pad;
        scales[7] *= pad;
        inputs.extend(scales);
        inputs.extend((0..p.components.len()).map(|i| eq_index(&q.z0, i) * eq_index(&q.z, i)));
        inputs.extend_from_slice(&o.gamma);
        #[cfg(feature = "profile-verifier")]
        let _opening = tracing::info_span!("Evaluate V-SPARK opening").entered();
        self.fresh.evaluate(&inputs)
    }
}

impl Matrix for VsparkMatrix {
    fn eval(&self, point: &[E]) -> Result<E> {
        self.point.evaluate(point)
    }
    #[cfg(feature = "prover")]
    fn support(&self) -> (&[u128], &[u128]) {
        (&self.products.rows, &self.products.columns)
    }
    #[cfg(feature = "prover")]
    fn forward(&self, columns: &[F128]) -> Vec<F128> {
        self.products.forward(columns)
    }
    #[cfg(feature = "prover")]
    fn backward(&self, rows: &[F128]) -> Vec<F128> {
        self.products.backward(rows)
    }
    #[cfg(feature = "prover")]
    fn forward_eq(&self, point: &[F128], suffix: &[F128]) -> Vec<F128> {
        self.forward.eval(point, suffix)
    }
    #[cfg(feature = "prover")]
    fn backward_eq(&self, point: &[F128]) -> Vec<F128> {
        self.transpose.eval(point, &[])
    }
}

// A point uses the protocol coordinates directly. A fresh functional supplies
// three row points, u, channel scales, component weights and gamma, in order.
fn expression(
    p: &Program,
    d: &Dictionary,
    windows: &[Window<'_>],
    chunk: usize,
    fresh: bool,
) -> Result<MatrixOpening> {
    let a = usize::from(p.output_bits);
    let row = if fresh { 0..a } else { 3..3 + a };
    let selector = if fresh { 3 * a } else { row.end };
    let col = selector + 1..selector + 1 + usize::from(p.input_bits);
    let scales = col.end;
    let components = scales + 8;
    let gamma = components + p.components.len();
    let mut b = Builder::new(d, row, col.clone(), chunk)?;
    if fresh {
        b.fresh = Some(RowInputs {
            boolean: a,
            tuple: 2 * a,
            word_bits: p.words(),
            gamma,
        });
    }
    let linear = b.eq(selector..selector + 1, 0);
    let affine = b.eq(selector..selector + 1, 1);
    let origin = b.eq(col, 0);
    let constant = b.mul(affine, origin);
    let mut sums = Vec::new();
    for component in windows.chunk_by(|a, b| a.component == b.component) {
        let mut channels = Vec::new();
        for channel in component.chunk_by(|a, b| a.channel == b.channel) {
            let mut parts = Vec::new();
            for w in channel {
                let value = b.matrix(w.map.matrix(), w.range.clone(), w.target, w.basis);
                let terms = w
                    .constant_bits()
                    .map(|pos| b.bias(w.basis, w.target + (pos - w.range.start)))
                    .collect();
                let bias = b.sum(terms);
                parts.push(b.mul(linear, value));
                parts.push(b.mul(constant, bias));
            }
            let value = b.sum(parts);
            let op = channel[0].channel;
            let weight = if fresh {
                b.input(scales + op)
            } else {
                b.eq(0..3, op)
            };
            channels.push(b.mul(weight, value));
        }
        let value = b.sum(channels);
        let i = component[0].component;
        let weight = if fresh {
            b.input(components + i)
        } else {
            b.eq(scales..p.tensor_dimension(), i)
        };
        sums.push(b.mul(weight, value));
    }
    let result = b.sum(sums);
    let dim = if fresh {
        gamma + p.tuple_words as usize
    } else {
        p.tensor_dimension()
    };
    Ok(b.finish(dim, result))
}

// One identity leaf supplies all copied words of the fixed right tuple.
fn fixed_port(d: &mut Dictionary, id: usize, c: &Component) -> AffineMap {
    let identity = d.intern(Block::MulPower(0));
    let terms: Vec<_> = c
        .port_lanes()
        .enumerate()
        .map(|(i, source)| Term {
            source,
            target: (2 + i) * 64,
            matrix: identity,
        })
        .collect();
    let words = 2 + terms.len();
    let cols = terms.last().unwrap().source + 64;
    let matrix = d.intern(Block::Sum {
        rows: words * 64,
        cols,
        terms,
    });
    let mut constant = vec![0; words];
    constant[1] = id as u64;
    d.affine(matrix, constant)
}
