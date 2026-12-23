use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// An immutable definition in one dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatrixId {
    owner: usize,
    index: usize,
}

/// XOR the child matrix's output at `target`, reading input at `source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Term {
    pub source: usize,
    pub target: usize,
    pub matrix: MatrixId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Matrix {
    /// Up to 64 rows and 64 columns. Each nonzero coefficient is encoded as
    /// `(column << 6) | row`. Entries must be strictly increasing.
    Binary {
        rows: usize,
        cols: usize,
        entries: Box<[u16]>,
    },
    /// The 64 × 64 linear map multiplying by X^k in K, for k in 0..64.
    MulPower(u32),
    /// Overlapping placements add by XOR. An empty sum is the zero matrix.
    Sum {
        rows: usize,
        cols: usize,
        terms: Vec<Term>,
    },
}

pub(super) fn coordinates(entry: u16) -> (usize, usize) {
    ((entry >> 6) as usize, (entry & 63) as usize)
}

impl Matrix {
    /// (output bits, input bits)
    pub fn dimensions(&self) -> (usize, usize) {
        match self {
            Self::Binary { rows, cols, .. } => (*rows, *cols),
            Self::MulPower(_) => (64, 64),
            Self::Sum { rows, cols, .. } => (*rows, *cols),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffineMap {
    pub(super) matrix: MatrixId,
    pub(super) constant: Vec<u64>,
}

impl AffineMap {
    pub fn matrix(&self) -> MatrixId {
        self.matrix
    }
    pub fn constant(&self) -> &[u64] {
        &self.constant
    }
}

#[derive(Debug)]
pub struct Dictionary {
    owner: usize,
    matrices: Vec<Arc<Matrix>>,
    ids: HashMap<Arc<Matrix>, MatrixId>,
}

impl Default for Dictionary {
    fn default() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let owner = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .expect("exhausted dictionary identifiers");
        Self {
            owner,
            matrices: Vec::new(),
            ids: HashMap::new(),
        }
    }
}

pub(super) fn check_words(bits: usize, words: &[u64]) {
    assert_eq!(words.len(), bits.div_ceil(64), "wrong word count");
    if bits % 64 != 0 {
        assert_eq!(words[bits / 64] >> (bits % 64), 0, "nonzero padding");
    }
}

impl Dictionary {
    /// Definitions in insertion order, with all children before their parents.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = (MatrixId, &Matrix)> {
        self.matrices.iter().enumerate().map(|(index, m)| {
            (
                MatrixId {
                    owner: self.owner,
                    index,
                },
                m.as_ref(),
            )
        })
    }

    /// Stable index in the definition order, independent of process-local ownership.
    pub(crate) fn index(&self, id: MatrixId) -> usize {
        assert_eq!(id.owner, self.owner, "foreign matrix");
        id.index
    }

    pub fn get(&self, id: MatrixId) -> &Matrix {
        &self.matrices[self.index(id)]
    }

    /// Validate before insertion. Only existing children can be referenced,
    /// so a sum cannot introduce a cycle. Equality includes term order.
    pub fn intern(&mut self, matrix: Matrix) -> MatrixId {
        if let Some(&id) = self.ids.get(&matrix) {
            return id;
        }
        match &matrix {
            Matrix::Binary {
                rows,
                cols,
                entries,
            } => {
                assert!(*rows <= 64 && *cols <= 64, "oversized binary leaf");
                assert!(
                    entries.windows(2).all(|p| p[0] < p[1]),
                    "binary entries must be sorted and unique"
                );
                for &entry in entries {
                    let (col, row) = coordinates(entry);
                    assert!(col < *cols && row < *rows, "binary entry out of bounds");
                }
            }
            Matrix::MulPower(k) => assert!(*k < 64, "invalid basis exponent"),
            Matrix::Sum { rows, cols, terms } => {
                for term in terms {
                    let (height, width) = self.get(term.matrix).dimensions();
                    assert!(
                        term.source
                            .checked_add(width)
                            .is_some_and(|end| end <= *cols),
                        "source out of bounds"
                    );
                    assert!(
                        term.target
                            .checked_add(height)
                            .is_some_and(|end| end <= *rows),
                        "target out of bounds"
                    );
                }
            }
        }
        let id = MatrixId {
            owner: self.owner,
            index: self.matrices.len(),
        };
        let matrix = Arc::new(matrix);
        self.matrices.push(matrix.clone());
        self.ids.insert(matrix, id);
        id
    }

    /// Construct y = Mx + c with exactly one packed constant per output vector.
    pub fn affine(&self, matrix: MatrixId, constant: Vec<u64>) -> AffineMap {
        check_words(self.get(matrix).dimensions().0, &constant);
        AffineMap { matrix, constant }
    }
}
