//! Tiled recursive constraint systems with one packed-word WHIR commitment.
#![feature(generic_const_items, gca_const_items, gca_min_const_items)]
#![allow(incomplete_features)]

extern crate self as rcs;

mod custom;
pub mod description;
pub mod dsl;
pub mod error;
#[cfg(feature = "prover")]
mod kernels;
pub mod programs;
pub mod protocol;
pub mod transcript;
pub mod vspark;

pub use custom::CustomComponent;
pub use description::{Component, Program, Statement};
pub use error::{Error, Result};
pub use leanvm_verifier::{Digest, E, K};
/// LeanVM transcript bytes. Execution proofs append their level-zero row width in words.
pub type Proof = Vec<u8>;
pub use protocol::Protocol;
#[cfg(feature = "prover")]
pub use protocol::ProverWorkspace;

/// Version of the source RCS program description.
pub const PROTOCOL_VERSION: u32 = 14;
