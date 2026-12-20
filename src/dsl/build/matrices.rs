//! Static matrix data. No builder handles, native helper paths or advice are
//! needed to evaluate a component. All bit offsets are least-significant first.
use super::{AffineTerm, E, Image};

pub struct Matrices {
    pub root: usize,
    pub encoding: Encoding,
    pub definitions: &'static [Definition],
    /// Indexed by resolved component ID.
    pub components: &'static [Component],
}
pub enum Encoding {
    LeanVmE128C0C1,
}
pub enum Definition {
    Binary {
        input_bits: &'static [usize],
        outputs: &'static [Formula<usize>],
    },
    FieldScale([u64; 2]),
}
pub struct Formula<S: 'static> {
    pub bits: usize,
    pub constant: &'static [u64],
    pub terms: &'static [AffineTerm<S>],
}
#[derive(Clone, Copy)]
pub enum Operand {
    Witness(usize),
    Application(usize, usize),
}
pub struct Application {
    pub definition: usize,
    pub arguments: &'static [usize],
}
pub struct Component {
    pub symbol: &'static str,
    pub witness_bits: usize,
    /// Physical bit ranges (offset, length) in input order.
    pub inputs: &'static [(usize, usize)],
    pub applications: &'static [Application],
    pub expressions: &'static [Formula<Operand>],
    pub boolean: Abc,
    pub field: Abc,
    pub permutations: &'static [Permutation],
}
pub struct Abc {
    pub rows: usize,
    pub blocks: &'static [RowBlock],
}
pub struct RowBlock {
    pub row: usize,
    pub count: usize,
    /// Expression indices in A, B, C order.
    pub abc: [usize; 3],
}
pub struct Permutation {
    pub domain: usize,
    pub widths: &'static [usize],
    pub left: Side,
    pub right: Side,
}
pub struct Side {
    pub bits: usize,
    /// Tuples in insertion order, each containing (bit offset, expression)
    /// pairs in logical tuple order. Each side is independently word-padded.
    pub tuples: &'static [&'static [(usize, usize)]],
}

fn xor_bits(dst: &mut [u64], to: usize, src: &[u64], from: usize, len: usize) {
    for i in 0..len {
        let bit = src[(from + i) / 64] >> ((from + i) % 64) & 1;
        dst[(to + i) / 64] ^= bit << ((to + i) % 64);
    }
}
impl<S: Copy> Formula<S> {
    fn eval<'a>(&self, source: impl Fn(S) -> (&'a [u64], usize)) -> Vec<u64> {
        let mut result = self.constant.to_vec();
        result.resize(self.bits.div_ceil(64), 0);
        for t in self.terms {
            let (words, base) = source(t.source);
            xor_bits(
                &mut result,
                t.dst_offset,
                words,
                base + t.src_offset,
                t.length,
            );
        }
        result
    }
}
impl Matrices {
    /// Independent reference implementation for small exported declarations.
    /// Arguments refer only to earlier applications in the same component.
    pub fn evaluate(&self, id: usize, image: Image, witness: &[u64]) -> Vec<u64> {
        let c = &self.components[id];
        assert_eq!(witness.len(), c.witness_bits.div_ceil(64));
        let mut apps: Vec<Vec<Vec<u64>>> = Vec::new();
        let read = |i: usize, apps: &[Vec<Vec<u64>>]| {
            c.expressions[i].eval(|source| match source {
                Operand::Witness(offset) => (witness, offset),
                Operand::Application(a, lane) => (&apps[a][lane], 0),
            })
        };
        for app in c.applications {
            let args: Vec<_> = app.arguments.iter().map(|&i| read(i, &apps)).collect();
            let outputs = match &self.definitions[app.definition] {
                Definition::Binary { outputs, .. } => {
                    outputs.iter().map(|f| f.eval(|i| (&args[i], 0))).collect()
                }
                Definition::FieldScale([lo, hi]) => {
                    let p = E::new(*lo, *hi) * E::new(args[0][0], args[0][1]);
                    vec![vec![p.c0, p.c1]]
                }
            };
            apps.push(outputs);
        }
        match image {
            Image::Boolean(lane) | Image::Field(lane) => {
                let (abc, bits) = if matches!(image, Image::Field(_)) {
                    (&c.field, 128)
                } else {
                    (&c.boolean, 1)
                };
                let mut out = vec![0; (abc.rows * bits).div_ceil(64)];
                for block in abc.blocks {
                    xor_bits(
                        &mut out,
                        block.row * bits,
                        &read(block.abc[lane], &apps),
                        0,
                        block.count * bits,
                    );
                }
                out
            }
            Image::Left(domain) | Image::Right(domain) => {
                let p = c
                    .permutations
                    .iter()
                    .find(|p| p.domain == domain)
                    .expect("unknown permutation");
                let side = if matches!(image, Image::Left(_)) {
                    &p.left
                } else {
                    &p.right
                };
                let mut out = vec![0; side.bits.div_ceil(64)];
                for tuple in side.tuples {
                    for (&(offset, i), &bits) in tuple.iter().zip(p.widths) {
                        xor_bits(&mut out, offset, &read(i, &apps), 0, bits);
                    }
                }
                out
            }
        }
    }
}
