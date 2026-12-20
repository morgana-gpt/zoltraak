//! Structured V-SPARK declarations. Only the small reference evaluator expands
//! repeated applications to individual binary coefficients.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub struct Side {
    pub layout: Layout,
    /// Each tuple retains its logical positions after physical packing.
    pub tuples: Vec<Vec<(AffineUN, Location)>>,
}
#[derive(Debug)]
pub struct Permutation {
    pub schema: Vec<usize>,
    pub sides: [Side; 2],
}
impl Builder {
    fn port(&mut self, domain: usize, side: usize, tuple: &[AffineUN]) {
        assert!(!tuple.is_empty(), "empty permutation tuple");
        for &x in tuple {
            self.validate(x)
        }
        let schema: Vec<_> = tuple.iter().map(|x| x.n).collect();
        let p = self
            .data
            .permutations
            .entry(domain)
            .or_insert_with(|| Permutation {
                schema: schema.clone(),
                sides: Default::default(),
            });
        assert_eq!(p.schema, schema, "incompatible permutation tuple");
        let s = &mut p.sides[side];
        s.tuples
            .push(tuple.iter().map(|&x| (x, s.layout.allocate(x.n))).collect());
    }
    pub fn left(&mut self, domain: usize, tuple: &[AffineUN]) {
        self.port(domain, 0, tuple)
    }
    pub fn right(&mut self, domain: usize, tuple: &[AffineUN]) {
        self.port(domain, 1, tuple)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Image {
    Boolean(usize),
    /// Each group of 128 bits is one E element, c0 before c1.
    Field(usize),
    Left(usize),
    Right(usize),
}
/// Affine application shared by all destinations referring to this node.
#[derive(Debug)]
pub enum Source<'a> {
    Constant(&'a [u64]),
    Witness {
        bit: usize,
    },
    Apply {
        definition: usize,
        first: usize,
        second: Option<usize>,
    },
}
#[derive(Debug)]
pub struct Block {
    pub bit: usize,
    pub n: usize,
    pub expression: usize,
}
pub struct Map {
    pub bits: usize,
    pub blocks: Vec<Block>,
}
pub struct Declaration<'a> {
    pub definitions: &'a [Definition],
    pub sources: Vec<Source<'a>>,
    pub maps: BTreeMap<Image, Map>,
    pub permutations: &'a BTreeMap<usize, Permutation>,
    pub witness_bits: usize,
}

impl BuiltComponent {
    pub fn declaration(&self) -> Declaration<'_> {
        let sources = self
            .graph
            .exprs
            .iter()
            .map(|e| match e {
                Expr::Constant(v) => Source::Constant(v),
                Expr::Wire(loc) => Source::Witness {
                    bit: self.witness.offset(*loc),
                },
                Expr::Apply(i, a, b) => Source::Apply {
                    definition: *i,
                    first: a.id,
                    second: b.map(|x| x.id),
                },
            })
            .collect();
        let mut maps = BTreeMap::new();
        for (f, key) in [
            (&self.boolean, Image::Boolean as fn(usize) -> Image),
            (&self.field, Image::Field),
        ] {
            for lane in 0..3 {
                let blocks = f
                    .rows
                    .iter()
                    .map(|r| Block {
                        bit: f.layout.offset(r.location),
                        n: r.location.n,
                        expression: r.abc[lane].id,
                    })
                    .collect();
                maps.insert(
                    key(lane),
                    Map {
                        bits: f.layout.bits,
                        blocks,
                    },
                );
            }
        }
        for (&domain, p) in &self.permutations {
            for (key, s) in [Image::Left(domain), Image::Right(domain)]
                .into_iter()
                .zip(&p.sides)
            {
                let blocks = s
                    .tuples
                    .iter()
                    .flatten()
                    .map(|(x, loc)| Block {
                        bit: s.layout.offset(*loc),
                        n: x.n,
                        expression: x.id,
                    })
                    .collect();
                maps.insert(
                    key,
                    Map {
                        bits: s.layout.bits,
                        blocks,
                    },
                );
            }
        }
        Declaration {
            definitions: self.definitions(),
            sources,
            maps,
            permutations: &self.permutations,
            witness_bits: self.witness.bits,
        }
    }
}

/// Sorted witness columns, plus a separate constant coefficient.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SparseRow {
    pub columns: BTreeSet<usize>,
    pub constant: bool,
}
impl Declaration<'_> {
    fn row(
        &self,
        node: usize,
        i: usize,
        cache: &mut HashMap<(usize, usize), SparseRow>,
    ) -> SparseRow {
        if let Some(r) = cache.get(&(node, i)) {
            return r.clone();
        }
        let r = match self.sources[node] {
            Source::Constant(v) => SparseRow {
                constant: v[i / 64] >> (i % 64) & 1 != 0,
                ..Default::default()
            },
            Source::Witness { bit } => SparseRow {
                columns: BTreeSet::from([bit + i]),
                constant: false,
            },
            Source::Apply {
                definition,
                first,
                second,
            } => {
                let d = self.definitions[definition];
                let size = width(d.input_n);
                use Transform::*;
                match d.op {
                    Half { high } => self.row(first, i + if high { size / 2 } else { 0 }, cache),
                    Join => {
                        if i < size {
                            self.row(first, i, cache)
                        } else {
                            self.row(second.unwrap(), i - size, cache)
                        }
                    }
                    Extend { low, to } => {
                        let start = if low { width(to) - size } else { 0 };
                        if (start..start + size).contains(&i) {
                            self.row(first, i - start, cache)
                        } else {
                            SparseRow::default()
                        }
                    }
                    Shift { up, amount } => {
                        let j = if up {
                            i.checked_sub(amount)
                        } else {
                            i.checked_add(amount)
                        };
                        j.filter(|&j| j < size)
                            .map(|j| self.row(first, j, cache))
                            .unwrap_or_default()
                    }
                    Xor => {
                        let a = self.row(first, i, cache);
                        let b = self.row(second.unwrap(), i, cache);
                        SparseRow {
                            constant: a.constant ^ b.constant,
                            columns: &a.columns ^ &b.columns,
                        }
                    }
                    Not => {
                        let mut r = self.row(first, i, cache);
                        r.constant ^= true;
                        r
                    }
                }
            }
        };
        cache.insert((node, i), r.clone());
        r
    }
    pub fn expand(&self, image: Image) -> Vec<SparseRow> {
        let m = &self.maps[&image];
        let mut rows = vec![SparseRow::default(); m.bits];
        let mut cache = HashMap::new();
        for b in &m.blocks {
            for i in 0..width(b.n) {
                rows[b.bit + i] = self.row(b.expression, i, &mut cache);
            }
        }
        rows
    }
    pub fn evaluate(&self, image: Image, witness: &[u64]) -> Vec<u64> {
        assert_eq!(witness.len(), self.witness_bits.div_ceil(64));
        let rows = self.expand(image);
        let mut out = vec![0; rows.len().div_ceil(64)];
        for (i, r) in rows.into_iter().enumerate() {
            let bit = r.columns.into_iter().fold(r.constant as u64, |v, j| {
                v ^ (witness[j / 64] >> (j % 64) & 1)
            });
            out[i / 64] |= bit << (i % 64);
        }
        out
    }
}
