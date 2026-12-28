//! The key producer chooses the program representation. The same linear
//! checks also work on Keccak's fixed round matrix.
use super::{Channel, Entry, Program, TemplateClaim, key::KeyHash, shape::ensure};
use crate::{
    Digest, E, Result,
    transcript::{ONE, ZERO, eq_index},
};
#[cfg(feature = "prover")]
use primitives::field::F128;

#[cfg(feature = "prover")]
mod sparse;

/// A linear check over a matrix T. Products accept arbitrary weights,
/// including combinations of equality tables.
pub trait Matrix: Send + Sync {
    /// Evaluate eq(r)ᵀ T eq(c) at the concatenated point (r, c).
    /// Coordinates within each axis start at the least significant bit.
    fn eval(&self, point: &[E]) -> Result<E>;

    /// Sorted live row and column indices, in the order used by both products.
    #[cfg(feature = "prover")]
    fn support(&self) -> (&[u128], &[u128]);
    /// T times a vector on the live columns. The fold prover distributes
    /// these calls across workers, so each call must stay on its worker.
    #[cfg(feature = "prover")]
    fn forward(&self, columns: &[F128]) -> Vec<F128>;
    /// T transposed times a vector on the live rows.
    #[cfg(feature = "prover")]
    fn backward(&self, rows: &[F128]) -> Vec<F128>;

    /// T eq(point), optionally weighted by a second equality polynomial
    /// on the high component coordinates of a fresh program claim. The
    /// default applies explicit weights on the live columns. A structured
    /// matrix can evaluate directly on the point without expanding them.
    #[cfg(feature = "prover")]
    fn forward_eq(&self, point: &[F128], suffix: &[F128]) -> Vec<F128> {
        self.forward(&restrict(self.support().1, point, suffix))
    }

    /// Tᵀ eq(point) at the common row challenge.
    #[cfg(feature = "prover")]
    fn backward_eq(&self, point: &[F128]) -> Vec<F128> {
        self.backward(&restrict(self.support().0, point, &[]))
    }
}

#[cfg(feature = "prover")]
fn restrict(indices: &[u128], point: &[F128], suffix: &[F128]) -> Vec<F128> {
    use primitives::multilinear::eq_table_serial;
    // Keccak's 11 wire coordinates fit in one table. Keep large sparse
    // axes bounded even when the tensor index is wider than a machine word.
    const BITS: usize = 11;
    let mut tables = Vec::new();
    for coordinates in [point, suffix] {
        let shift = point.len() - coordinates.len();
        for (i, chunk) in coordinates.chunks(BITS).enumerate() {
            tables.push((shift + BITS * i, eq_table_serial(chunk)));
        }
    }
    indices
        .iter()
        .map(|&index| {
            tables
                .iter()
                .map(|(offset, t)| t[(index >> offset) as usize & (t.len() - 1)])
                .reduce(|x, y| x * y)
                .unwrap_or(F128::ONE)
        })
        .collect()
}

/// The program tensor also supports the weighted opening of a fresh proof.
/// Its column coordinates include the affine selector, source and component.
pub trait ProgramMatrix: Matrix {
    fn program(&self) -> &Program;
    /// Domain-separated commitment to the actual matrix description. The
    /// verifier binds the profile, dimensions and component layout separately.
    fn matrix_digest(&self) -> Digest;
    /// Metadata retained by keys built from the component DSL.
    fn program_stats(&self) -> Option<&super::ProgramStats> {
        None
    }
    /// Compiled V-SPARK support, product plan and opening expressions.
    #[cfg(feature = "prover")]
    fn linear_layer_stats(&self) -> Option<super::LinearLayerStats> {
        None
    }
    /// Evaluate the channel and component weights of an unfolded proof.
    fn eval_fresh(&self, claim: &TemplateClaim) -> Result<E>;
}

/// An explicit matrix for a key supplied as individual tensor entries.
pub struct NaiveMatrix {
    program: Program,
    fixed: Vec<Entry>,
    #[cfg(feature = "prover")]
    products: std::sync::OnceLock<sparse::Products>,
}

pub(super) fn fixed_entries(program: &Program) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (id, component) in program
        .components
        .iter()
        .enumerate()
        .filter(|(_, c)| c.custom())
    {
        let mut emit = |row, column, value| {
            entries.push(Entry {
                channel: Channel::Right,
                row,
                column,
                component: id as u32,
                coefficient: [value, 0],
            })
        };
        if id != 0 {
            emit(1, None, id as u64);
        }
        for (lane, start) in component.port_lanes().enumerate() {
            for bit in 0..64 {
                emit((lane + 2) as u32, Some((start + bit) as u32), 1 << bit);
            }
        }
    }
    entries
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
}

impl ProgramMatrix for NaiveMatrix {
    fn program(&self) -> &Program {
        &self.program
    }
    fn matrix_digest(&self) -> Digest {
        let mut hash = KeyHash::new(b"RCSsp001");
        hash.words(&[(self.program.tensor.len() + self.fixed.len()) as u64]);
        for e in self.entries() {
            hash.words(&[
                e.component.into(),
                e.channel as u64,
                e.row.into(),
                e.column.map_or(1, |x| 2 * u64::from(x)),
                e.coefficient[0],
                e.coefficient[1],
            ]);
        }
        hash.finish()
    }
    fn eval_fresh(&self, q: &TemplateClaim) -> Result<E> {
        q.validate(&self.program)?;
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
        Ok(sums
            .iter()
            .enumerate()
            .map(|(c, terms)| {
                crate::transcript::dot(terms, &q.operands.scales)
                    * eq_index(&q.z0, c)
                    * eq_index(&q.z, c)
            })
            .sum::<E>())
    }
}

impl Matrix for NaiveMatrix {
    fn eval(&self, point: &[E]) -> Result<E> {
        ensure(
            point.len() == self.program.tensor_dimension(),
            "matrix point dimension",
        )?;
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
        Ok(sums
            .iter()
            .enumerate()
            .map(|(c, v)| eq_index(z, c) * crate::transcript::dot(&op, v))
            .sum::<E>())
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
