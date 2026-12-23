//! V-SPARK describes binary linear maps by placing reusable submatrices.
//! Offsets are relative to the enclosing matrix, in bits. Bit zero is the
//! least significant bit of the first word. Unused high bits must be zero.
//!
//! A dictionary is append-only. Construct leaves first, then sums that refer
//! to them. Affine constants belong to the final map and are XORed once.
//!
//! ```
//! use rcs::vspark::{Dictionary, Matrix};
//! let mut d = Dictionary::default();
//! // Swap the two input bits, then flip the low output bit.
//! let swap = d.intern(Matrix::Binary { rows: 2, cols: 2, entries: Box::new([1, 64]) });
//! let map = d.affine(swap, vec![1]);
//! assert_eq!(d.evaluate_affine(&map, &[1]), [3]);
//! ```

mod evaluate;
mod matrix;
pub(crate) mod opening;
pub use matrix::{AffineMap, Dictionary, Matrix, MatrixId, Term};
pub use opening::{MatrixOpening, OpeningStats};

#[cfg(test)]
mod tests;
