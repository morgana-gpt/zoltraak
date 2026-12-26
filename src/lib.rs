//! Tiled recursive constraint systems with one packed-word WHIR commitment.
#![feature(generic_const_items, gca_const_items, gca_min_const_items)]
#![allow(incomplete_features)]

extern crate self as rcs;

pub mod description;
pub mod dsl;
pub mod error;
#[cfg(feature = "prover")]
mod kernels;
pub mod programs;
pub mod transcript;
pub mod verifier;
pub mod vspark;

pub use description::{Component, Program, Statement};
pub use error::{Error, Result};
pub use leanvm_verifier::{Digest, E, K};
/// LeanVM transcript bytes. Execution proofs append their level-zero row width in words.
pub type Proof = Vec<u8>;
pub use verifier::Verifier;
#[cfg(feature = "prover")]
pub use verifier::prover::ProverWorkspace;

/// Version of the source RCS program description.
pub const PROTOCOL_VERSION: u32 = 14;
