//! Disjoint wall times in the fold prover. Timers surround batches on
//! the calling thread so parallel workers do not count the same time twice.
use std::time::{Duration, Instant};

#[derive(Default, Debug, Clone, Copy)]
pub struct FoldProfile {
    pub tensor: MatrixProfile,
    pub keccak: MatrixProfile,
    /// Round messages absorbed and Fiat–Shamir challenges sampled.
    pub transcript: Duration,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct MatrixProfile {
    /// All incoming column points, including the shared inherited point.
    pub forward: Duration,
    /// The single product at the common row point.
    pub transpose: Duration,
    /// Initial contraction into the first block of row coordinates.
    pub row_setup: Duration,
    /// Messages, binding and all subsequent row blocks.
    pub row_rounds: Duration,
    /// Initial contraction of the transposed image against all column weights.
    pub column_setup: Duration,
    /// Messages, binding and all subsequent column blocks.
    pub column_rounds: Duration,
}

impl MatrixProfile {
    pub fn sumcheck(&self) -> Duration {
        self.row_setup + self.row_rounds + self.column_setup + self.column_rounds
    }

    pub fn total(&self) -> Duration {
        self.forward + self.transpose + self.sumcheck()
    }
}

#[inline(always)]
pub(super) fn measure<const PROFILE: bool, T>(time: &mut Duration, f: impl FnOnce() -> T) -> T {
    if !PROFILE {
        return f();
    }
    let start = Instant::now();
    let result = f();
    *time += start.elapsed();
    result
}
