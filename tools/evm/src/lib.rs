//! Generic internal Osaka execution/advice stage of EVM witness generation.
//! Native execution is not RCS proof authority.
pub mod admission;
#[cfg(feature = "prover")]
pub mod benchmark;
pub mod block_witness;
mod db;
pub mod execution;
pub mod input;
mod native;
mod phase;
mod resource_advice;
mod trace;
