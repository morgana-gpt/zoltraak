//! Structured V-SPARK declarations. Only the small reference evaluator expands
//! repeated applications to individual binary coefficients.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub struct Side {
    pub layout: Layout<Image>,
    /// Each tuple retains its logical positions after physical packing.
    pub tuples: Vec<Vec<TargetUN>>,
}
#[derive(Debug)]
pub struct Permutation {
    pub schema: Vec<usize>,
    pub sides: [Side; 2],
}
impl<C> Builder<'_, C> {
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
        let image = [Image::Left(domain), Image::Right(domain)][side];
        s.tuples.push(
            tuple
                .iter()
                .map(|&expression| TargetUN {
                    location: s.layout.allocate(expression.n, image),
                    expression,
                })
                .collect(),
        );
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
    pub definitions: &'a [Arc<AffineDefinition>],
    pub applications: &'a [AffineApplication],
    pub expressions: &'a [Expression],
    pub witness: &'a Layout<Witness>,
    pub maps: BTreeMap<Image, Map>,
    pub permutations: &'a BTreeMap<usize, Permutation>,
    pub witness_bits: usize,
}

impl BuiltComponent {
    /// Each assignment carries its own image, independent of evaluation order.
    pub fn targets(&self) -> impl Iterator<Item = TargetUN> + '_ {
        self.boolean
            .rows
            .iter()
            .chain(&self.field.rows)
            .flatten()
            .chain(
                self.permutations
                    .values()
                    .flat_map(|p| &p.sides)
                    .flat_map(|s| &s.tuples)
                    .flatten(),
            )
            .copied()
    }

    pub fn image_layout(&self, image: Image) -> &Layout<Image> {
        match image {
            Image::Boolean(0..=2) => &self.boolean.layout,
            Image::Field(0..=2) => &self.field.layout,
            Image::Left(domain) => &self.permutations[&domain].sides[0].layout,
            Image::Right(domain) => &self.permutations[&domain].sides[1].layout,
            _ => panic!("invalid ABC lane"),
        }
    }

    pub fn declaration(&self) -> Declaration<'_> {
        // Preserve empty images as well as populated ones.
        let abc = (0..3).flat_map(|i| [Image::Boolean(i), Image::Field(i)]);
        let ports = self
            .permutations
            .keys()
            .flat_map(|&id| [Image::Left(id), Image::Right(id)]);
        let mut maps = BTreeMap::new();
        for image in abc.chain(ports) {
            maps.insert(
                image,
                Map {
                    bits: self.image_layout(image).bits,
                    blocks: Vec::new(),
                },
            );
        }
        for target in self.targets() {
            let loc = target.location;
            maps.get_mut(&loc.image).unwrap().blocks.push(Block {
                bit: self.image_layout(loc.image).offset(loc),
                n: loc.n,
                expression: target.expression.id,
            });
        }
        Declaration {
            definitions: self.definitions(),
            applications: self.applications(),
            expressions: &self.ir.exprs,
            witness: &self.witness,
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
impl<S> AffineTerm<S> {
    fn source_bit(&self, dst: usize) -> Option<usize> {
        dst.checked_sub(self.dst_offset)
            .filter(|&i| i < self.length)
            .map(|i| self.src_offset + i)
    }
}
impl SparseRow {
    fn toggle(&mut self, column: usize) {
        if !self.columns.insert(column) {
            self.columns.remove(&column);
        }
    }
}
#[derive(Default)]
struct Expansion {
    rows: HashMap<(usize, usize), SparseRow>,
    /// Only the reference expander materializes binary rows of a scale.
    scales: HashMap<usize, [u128; 128]>,
}
impl Declaration<'_> {
    fn row(&self, node: usize, i: usize, cache: &mut Expansion) -> SparseRow {
        if let Some(r) = cache.rows.get(&(node, i)) {
            return r.clone();
        }
        let expr = &self.expressions[node];
        let mut r = SparseRow {
            constant: expr
                .constant
                .get(i / 64)
                .is_some_and(|v| (v >> (i % 64)) & 1 != 0),
            ..Default::default()
        };
        for t in &expr.terms {
            let Some(bit) = t.source_bit(i) else { continue };
            match t.source {
                Source::Witness(w) => r.toggle(self.witness.offset(w.location) + bit),
                Source::Application(id, lane) => {
                    let app = &self.applications[id];
                    let mut add = |arg: usize, j: usize, cache: &mut Expansion| {
                        let sub = self.row(app.arguments[arg].id, j, cache);
                        r.constant ^= sub.constant;
                        for column in sub.columns {
                            r.toggle(column);
                        }
                    };
                    match self.definitions[app.definition].as_ref() {
                        AffineDefinition::Binary(b) => {
                            let output = &b.outputs()[lane];
                            let constant = (output.constant[bit / 64] >> (bit % 64)) & 1 != 0;
                            for param in &output.terms {
                                if let Some(j) = param.source_bit(bit) {
                                    add(param.source, j, cache);
                                }
                            }
                            r.constant ^= constant;
                        }
                        AffineDefinition::FieldScale(k) => {
                            let mut sources =
                                cache.scales.entry(app.definition).or_insert_with(|| {
                                    let mut rows = [0u128; 128];
                                    for i in 0..128 {
                                        let basis = 1u128 << i;
                                        let p = *k * E::new(basis as u64, (basis >> 64) as u64);
                                        let mut column = p.c0 as u128 | ((p.c1 as u128) << 64);
                                        while column != 0 {
                                            rows[column.trailing_zeros() as usize] |= basis;
                                            column &= column - 1;
                                        }
                                    }
                                    rows
                                })[bit];
                            while sources != 0 {
                                add(0, sources.trailing_zeros() as usize, cache);
                                sources &= sources - 1;
                            }
                        }
                    }
                }
            }
        }
        cache.rows.insert((node, i), r.clone());
        r
    }
    pub fn expand(&self, image: Image) -> Vec<SparseRow> {
        let m = &self.maps[&image];
        let mut rows = vec![SparseRow::default(); m.bits];
        let mut cache = Expansion::default();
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
