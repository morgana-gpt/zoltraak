//! Static matrix data. No builder handles, native helper paths or advice are
//! needed to evaluate a component. All bit offsets are least-significant first.
use super::{AffineTerm, E, Image, Part, layout};

/// One logical value, in low-to-high bit order regardless of physical placement.
pub type Placement = &'static [Part];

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
    Witness(Placement),
    Application(usize, usize),
}
pub struct Application {
    pub definition: usize,
    pub arguments: &'static [usize],
}
pub struct Component {
    pub symbol: &'static str,
    pub custom: Option<super::CustomComponent>,
    pub witness_bits: usize,
    /// Placement and bit width of each materialized input in input order.
    pub inputs: &'static [(Placement, usize)],
    pub applications: &'static [Application],
    pub expressions: &'static [Formula<Operand>],
    pub boolean: Abc,
    pub field: Abc,
    pub left: Side,
    pub right: Side,
}
pub struct Abc {
    pub rows: usize,
    pub blocks: &'static [RowBlock],
}
pub struct RowBlock {
    /// The three operands have identical bit placements in their respective images.
    pub parts: Placement,
    /// Expression indices in A, B, C order.
    pub abc: [usize; 3],
}
pub struct Side {
    pub bits: usize,
    /// Each lane is (bit offset, expression index). Offsets are cumulative
    /// logical widths in declaration order, including across tuple boundaries.
    pub tuples: &'static [&'static [(usize, usize)]],
}

fn xor_bits(dst: &mut [u64], to: usize, src: &[u64], from: usize, len: usize) {
    for i in 0..len {
        let bit = src[(from + i) / 64] >> ((from + i) % 64) & 1;
        dst[(to + i) / 64] ^= bit << ((to + i) % 64);
    }
}
impl<S: Copy> Formula<S> {
    fn eval<'a>(&self, source: impl Fn(S) -> (&'a [u64], Option<Placement>)) -> Vec<u64> {
        let mut result = self.constant.to_vec();
        result.resize(self.bits.div_ceil(64), 0);
        for t in self.terms {
            let (words, parts) = source(t.source);
            if let Some(parts) = parts {
                for p in layout::slice(parts, t.src_offset, t.length) {
                    xor_bits(
                        &mut result,
                        t.dst_offset + p.logical,
                        words,
                        p.offset,
                        p.bits,
                    );
                }
            } else {
                xor_bits(&mut result, t.dst_offset, words, t.src_offset, t.length);
            }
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
                Operand::Witness(parts) => (witness, Some(parts)),
                Operand::Application(a, lane) => (&apps[a][lane], None),
            })
        };
        for app in c.applications {
            let args: Vec<_> = app.arguments.iter().map(|&i| read(i, &apps)).collect();
            let outputs = match &self.definitions[app.definition] {
                Definition::Binary { outputs, .. } => outputs
                    .iter()
                    .map(|f| f.eval(|i| (&args[i], None)))
                    .collect(),
                Definition::FieldScale([lo, hi]) => {
                    let p = E::new(*lo, *hi) * E::new(args[0][0], args[0][1]);
                    vec![vec![p.c0, p.c1]]
                }
            };
            apps.push(outputs);
        }
        let store = |out: &mut [u64], parts: Placement, i| {
            let value = read(i, &apps);
            for p in parts {
                xor_bits(out, p.offset, &value, p.logical, p.bits);
            }
        };
        match image {
            Image::Boolean(lane) | Image::Field(lane) => {
                let (abc, bits) = if matches!(image, Image::Field(_)) {
                    (&c.field, 128)
                } else {
                    (&c.boolean, 1)
                };
                let mut out = vec![0; (abc.rows * bits).div_ceil(64)];
                for block in abc.blocks {
                    store(&mut out, block.parts, block.abc[lane]);
                }
                out
            }
            Image::Left | Image::Right => {
                let side = if image == Image::Left {
                    &c.left
                } else {
                    &c.right
                };
                let mut out = vec![0; side.bits.div_ceil(64)];
                for tuple in side.tuples {
                    for &(offset, i) in *tuple {
                        xor_bits(&mut out, offset, &read(i, &apps), 0, c.expressions[i].bits);
                    }
                }
                out
            }
        }
    }
}
