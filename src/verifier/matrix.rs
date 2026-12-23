//! Matrix selection is a key construction decision. Challenges and proofs never
//! select a representation. Both implementations bind the same canonical program.
use super::{Entry, Program, TemplateClaim, keccak, shape::ensure};
use crate::{
    E, Result,
    transcript::{ONE, ZERO, eq_index},
};
#[cfg(feature = "prover")]
use primitives::field::F128;

#[cfg(feature = "prover")]
mod sparse;

/// Point evaluations and the weighted functional emitted by a fresh proof.
#[derive(Clone, Copy)]
pub enum Evaluation<'a> {
    Point(&'a [E]),
    Fresh(&'a TemplateClaim),
}

/// The program matrix T has row coordinates (channel, output) and column
/// coordinates (affine selector, source, component), low coordinates first.
/// Vectors are restricted to the sorted live indices returned by support().
/// A fresh claim can multiply its equality weights by additional factors.
pub trait Matrix: Send + Sync {
    fn program(&self) -> &Program;
    fn eval(&self, query: Evaluation<'_>) -> Result<E>;

    #[cfg(feature = "prover")]
    fn support(&self) -> (&[u128], &[u128]);
    /// T times a vector on the live columns. The fold prover distributes
    /// these calls across workers, so each call must stay on its worker.
    #[cfg(feature = "prover")]
    fn forward(&self, columns: &[F128]) -> Vec<F128>;
    /// T transposed times a vector on the live rows.
    #[cfg(feature = "prover")]
    fn backward(&self, rows: &[F128]) -> Vec<F128>;
}

/// An explicit matrix for a key supplied as individual tensor entries.
pub struct NaiveMatrix {
    program: Program,
    fixed: Vec<Entry>,
    #[cfg(feature = "prover")]
    products: std::sync::OnceLock<sparse::Products>,
}

pub(super) fn fixed_entries(program: &Program) -> Vec<Entry> {
    program
        .components
        .iter()
        .position(|c| c.keccak)
        .map(keccak::fixed_entries)
        .unwrap_or_default()
}

impl NaiveMatrix {
    pub fn new(program: Program) -> Result<Self> {
        program.validate()?;
        let fixed = fixed_entries(&program);
        Ok(Self {
            program,
            fixed,
            #[cfg(feature = "prover")]
            products: Default::default(),
        })
    }
    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.program.tensor.iter().chain(&self.fixed)
    }
    #[cfg(feature = "prover")]
    fn products(&self) -> &sparse::Products {
        self.products.get_or_init(|| sparse::Products::new(self))
    }

    fn fresh(&self, q: &TemplateClaim) -> E {
        let chunk = usize::from(self.program.profile.chunk_bits);
        let [native, boolean, slot, source] = [
            &q.operands.native,
            &q.operands.boolean,
            &q.operands.slot,
            &q.u,
        ]
        .map(|v| Lookup::new(v, chunk));
        let words = self.program.words();
        let mask = (1 << words) - 1;
        let mut sums = vec![[ZERO; 8]; self.program.components.len()];
        for e in self.entries() {
            let op = e.channel as usize;
            let row = e.row as usize;
            let w = match op {
                0..=2 => native.at(row),
                3..=5 => boolean.at(row),
                _ => q.operands.gamma[row & mask] * slot.at(row >> words),
            };
            let v = w * source.at(e.column.map_or(1, |x| 2 * x as usize));
            sums[e.component as usize][op] += if e.value() == ONE { v } else { v * e.value() };
        }
        sums.iter()
            .enumerate()
            .map(|(c, terms)| {
                crate::transcript::dot(terms, &q.operands.scales)
                    * eq_index(&q.z0, c)
                    * eq_index(&q.z, c)
            })
            .sum::<E>()
    }

    fn point(&self, point: &[E]) -> E {
        let (op, t) = point.split_at(3);
        let (a, t) = t.split_at(self.program.output_bits as usize);
        let (u, z) = t.split_at(1 + self.program.input_bits as usize);
        let [a, u] = [a, u].map(|v| Lookup::new(v, self.program.profile.chunk_bits as usize));
        let mut sums = vec![[ZERO; 8]; self.program.components.len()];
        for e in self.entries() {
            let v = a.at(e.row as usize) * u.at(e.column.map_or(1, |x| 2 * x as usize));
            sums[e.component as usize][e.channel as usize] +=
                if e.value() == ONE { v } else { v * e.value() };
        }
        let op = crate::transcript::eq_kernel(op);
        sums.iter()
            .enumerate()
            .map(|(c, v)| eq_index(z, c) * crate::transcript::dot(&op, v))
            .sum::<E>()
    }
}

impl Matrix for NaiveMatrix {
    fn program(&self) -> &Program {
        &self.program
    }
    fn eval(&self, query: Evaluation<'_>) -> Result<E> {
        match query {
            Evaluation::Point(point) => {
                ensure(
                    point.len() == self.program.tensor_dimension(),
                    "matrix point dimension",
                )?;
                Ok(self.point(point))
            }
            Evaluation::Fresh(q) => {
                q.validate(&self.program)?;
                Ok(self.fresh(q))
            }
        }
    }

    #[cfg(feature = "prover")]
    fn support(&self) -> (&[u128], &[u128]) {
        let p = self.products();
        (&p.rows, &p.columns)
    }
    #[cfg(feature = "prover")]
    fn forward(&self, columns: &[F128]) -> Vec<F128> {
        let p = self.products();
        (0..p.rows.len())
            .map(|i| p.forward.dot(i, columns))
            .collect()
    }
    #[cfg(feature = "prover")]
    fn backward(&self, rows: &[F128]) -> Vec<F128> {
        let p = self.products();
        parallel::map_collect(p.columns.len(), |i| p.transpose.dot(i, rows))
    }
}

// Small ordinary axes are reused across every nonzero coefficient. For wide
// sparse axes use the same chunked equality tables as the tiling evaluator.
enum Lookup {
    Table(Vec<E>),
    Chunks(super::tiling::Suffix),
}
impl Lookup {
    fn new(p: &[E], chunk: usize) -> Self {
        if p.len() <= 16 {
            Self::Table(crate::transcript::eq_kernel(p))
        } else {
            Self::Chunks(super::tiling::Suffix::new(p, chunk))
        }
    }
    fn at(&self, i: usize) -> E {
        match self {
            Self::Table(t) => t[i],
            Self::Chunks(t) => t.fixed(i as u64, 0),
        }
    }
}
