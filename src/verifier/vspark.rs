//! Point openings of the affine DSL's eight-channel program tensor.
//! Build once from the same extracted program as the ordinary verifier.
use super::{Accumulator, Channel, MatrixPair, Profile, keccak};
use crate::{
    Digest, E, Result,
    dsl::build::{BuiltProgram, Image, vspark::IMAGES},
    error::require,
    vspark::{
        AffineMap, Dictionary, Matrix, MatrixOpening, OpeningStats, Term,
        opening::{Builder, Wire},
    },
};
use std::ops::Range;

/// A prepared alternative to the sparse accumulator decision. This uses the
/// same program identity, point order and proof format. The separate
/// Keccak round matrix in a folded pair uses the existing verifier.
pub struct VsparkVerifier {
    id: Digest,
    opening: MatrixOpening,
}

impl VsparkVerifier {
    /// The sparse lowering fixes the public key and dimensions at setup.
    /// Online evaluation uses just the prepared V-SPARK expression.
    /// Choose 1..=16 bits per equality table independently of the proof
    /// profile. Three bits is a good starting point for XMSS.
    pub fn new(program: &BuiltProgram, profile: Profile, chunk_bits: usize) -> Result<Self> {
        let p = program.lower_sparse(profile)?;
        let id = p.identity()?;
        let mut maps = program.lower_vspark();
        if let Some(i) = p.components.iter().position(|c| c.keccak) {
            maps.components[i].right = keccak_port(&mut maps.dictionary, i);
        }

        // T(op, row, constant selector, source column, component).
        let row = 3..3 + usize::from(p.output_bits);
        let selector = row.end;
        let col = selector + 1..selector + 1 + usize::from(p.input_bits);
        let component = col.end..p.tensor_dimension();
        let mut b = Builder::new(&maps.dictionary, row, col.clone(), chunk_bits)?;
        let linear = b.eq(selector..selector + 1, 0);
        let affine = b.eq(selector..selector + 1, 1);
        let origin = b.eq(col, 0);
        let constant = b.mul(affine, origin);
        let mut components = Vec::new();
        for (i, (src, m)) in program.components.iter().zip(&maps.components).enumerate() {
            let mut channels = Vec::new();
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
                let mut parts = Vec::new();
                let mut add = |range: Range<usize>, target| {
                    let value = b.matrix(map.matrix(), range.clone(), target, basis);
                    let bias = constant_rows(&mut b, map, range, target, basis);
                    let a = b.mul(linear, value);
                    let c = b.mul(constant, bias);
                    parts.extend([a, c]);
                };
                if basis == 6 && !p.components[i].keccak {
                    // Physical tuple images are bit-tight, whereas the tensor
                    // starts each tuple at a separate power-of-two word slot.
                    let side = &src.permutation[usize::from(image == Image::Right)];
                    for (slot, tuple) in side.tuples.iter().enumerate() {
                        let start = side.layout.offset(tuple[0].location);
                        let n: usize = tuple.iter().map(|t| t.location.bits).sum();
                        add(start..start + n, slot << (p.words() + 6));
                    }
                } else {
                    add(0..rows, 0);
                }
                let value = b.sum(parts);
                let weight = b.eq(0..3, channel);
                channels.push(b.mul(weight, value));
            }
            let value = b.sum(channels);
            let weight = b.eq(component.clone(), i);
            components.push(b.mul(weight, value));
        }
        let result = b.sum(components);
        Ok(Self {
            id,
            opening: b.finish(p.tensor_dimension(), result),
        })
    }

    /// Evaluate the eight-channel tensor at a point in accumulator order.
    pub fn evaluate(&self, point: &[E]) -> Result<E> {
        self.opening.evaluate(point)
    }

    /// Check just the program tensor opening against this key.
    pub fn decide_accumulator(&self, q: &Accumulator) -> Result<()> {
        require(q.program_id == self.id, "V-SPARK program identity")?;
        require(
            self.evaluate(&q.point)? == q.value,
            "V-SPARK tensor opening",
        )
    }

    /// Decide both openings returned by a verified child fold.
    pub fn decide_pair(&self, q: &MatrixPair) -> Result<()> {
        self.decide_accumulator(&q.tensor)?;
        q.decide_keccak()
    }

    pub fn stats(&self) -> OpeningStats {
        self.opening.stats()
    }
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
    let identity = d.intern(Matrix::MulPower(0));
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
    let matrix = d.intern(Matrix::Sum {
        rows: 52 * 64,
        cols: keccak::OUTPUT + keccak::BITS,
        terms,
    });
    let mut constant = vec![0; 52];
    constant[1] = id as u64;
    d.affine(matrix, constant)
}
