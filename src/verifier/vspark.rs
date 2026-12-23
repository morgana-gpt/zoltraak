//! One matrix for all openings of the affine DSL's eight-channel program.
use super::{Channel, Evaluation, Matrix, Profile, Program, TemplateClaim, keccak};
use crate::{
    E, Result,
    dsl::build::{
        BuiltProgram, Image,
        vspark::{IMAGES, ProgramMatrices},
    },
    transcript::{ZERO, eq_index},
    vspark::{
        AffineMap, Dictionary, Matrix as Block, MatrixOpening, OpeningStats, Term,
        opening::{Builder, RowInputs, Wire},
    },
};
#[cfg(feature = "prover")]
use primitives::field::F128;
use std::ops::Range;
#[cfg(feature = "prover")]
mod products;

/// V-SPARK uses the canonical program encoding for the public key. Its point,
/// fresh and projected products are all prepared from the same dictionary.
pub struct VsparkMatrix {
    program: Program,
    point: MatrixOpening,
    fresh: MatrixOpening,
    #[cfg(feature = "prover")]
    products: products::Products,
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
            if basis == 6 && !p.components[component].keccak {
                // Physical tuple images are bit-tight. Each tensor slot
                // starts on a separate power-of-two word boundary.
                let side = &src.permutation[usize::from(image == Image::Right)];
                for (slot, tuple) in side.tuples.iter().enumerate() {
                    let start = side.layout.offset(tuple[0].location);
                    let n: usize = tuple.iter().map(|t| t.location.bits).sum();
                    add(start..start + n, slot << (p.words() + 6));
                }
            } else {
                add(0..rows, 0);
            }
        }
    }
    result
}

impl VsparkMatrix {
    /// Choose 1..=16 equality bits per table independently of the proof profile.
    pub fn new(built: &BuiltProgram, profile: Profile, chunk: usize) -> Result<Self> {
        let program = built.lower_sparse(profile)?;
        let mut maps = built.lower_vspark();
        if let Some(i) = program.components.iter().position(|c| c.keccak) {
            maps.components[i].right = keccak_port(&mut maps.dictionary, i);
        }
        let w = windows(built, &program, &maps);
        let d = &maps.dictionary;
        Ok(Self {
            point: expression(&program, d, &w, chunk, false)?,
            fresh: expression(&program, d, &w, chunk, true)?,
            #[cfg(feature = "prover")]
            products: products::Products::new(&program, d, &w),
            program,
        })
    }

    pub fn stats(&self) -> OpeningStats {
        self.point.stats()
    }

    fn evaluate_fresh(&self, q: &TemplateClaim) -> Result<E> {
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
        self.fresh.evaluate(&inputs)
    }
}

impl Matrix for VsparkMatrix {
    fn program(&self) -> &Program {
        &self.program
    }
    fn eval(&self, query: Evaluation<'_>) -> Result<E> {
        match query {
            Evaluation::Point(point) => self.point.evaluate(point),
            Evaluation::Fresh(q) => self.evaluate_fresh(q),
        }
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
                let bias = constant_rows(&mut b, w.map, w.range.clone(), w.target, w.basis);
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

fn constant_rows(
    b: &mut Builder<'_>,
    map: &AffineMap,
    range: Range<usize>,
    target: usize,
    basis: usize,
) -> Wire {
    let mut terms = Vec::new();
    for i in range.start / 64..range.end.div_ceil(64) {
        let mut bits = map.constant()[i];
        while bits != 0 {
            let pos = i * 64 + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if range.contains(&pos) {
                terms.push(b.bias(basis, target + (pos - range.start)));
            }
        }
    }
    b.sum(terms)
}

// The custom Keccak component contributes a single right tuple. Its 50
// copied words share one identity leaf. The internal rounds are separate.
fn keccak_port(d: &mut Dictionary, id: usize) -> AffineMap {
    let identity = d.intern(Block::MulPower(0));
    let mut terms = Vec::new();
    for (first, start) in [(2, keccak::INPUT), (27, keccak::OUTPUT)] {
        for i in 0..keccak::BITS / 64 {
            terms.push(Term {
                source: start + 64 * i,
                target: (first + i) * 64,
                matrix: identity,
            });
        }
    }
    let matrix = d.intern(Block::Sum {
        rows: 52 * 64,
        cols: keccak::OUTPUT + keccak::BITS,
        terms,
    });
    let mut constant = vec![0; 52];
    constant[1] = id as u64;
    d.affine(matrix, constant)
}
