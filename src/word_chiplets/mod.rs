//! Experimental word-first chiplet transport, separate from the v14 verifier.
//!
//! Local arithmetic and mandatory tuple matching share word-affine transport,
//! public layouts and one committed-word opening. Complete EVM resource laws
//! and distinguished accelerator adapters remain separate integration work.
pub mod add64;
pub mod and64;
pub mod bit_bridge;
pub mod boolean_gkr;
pub mod challenge;
pub mod code_byte;
pub mod dyadic;
pub mod factored;
pub mod functional;
pub mod fused_coefficients;
#[cfg(feature = "prover")]
pub mod fused_prefix;
pub mod keccak;
pub mod keccak_be;
pub mod keccak_state;
pub mod mask64;
pub mod matrix;
pub mod narrow21;
pub mod permutation;
pub mod primary;
pub mod protocol;
pub mod raw_gkr;
pub mod relations;
pub mod repeated_map;
pub mod rs64_field;
#[cfg(feature = "word-chiplets-baseline")]
pub mod shift64;
pub mod tiling;
mod weight_table;
pub mod word_opening;

pub mod staged;
mod staged_prefix;

#[cfg(feature = "prover")]
mod implicit_tiles;

#[cfg(feature = "prover")]
mod packed_frontier;

#[cfg(feature = "prover")]
pub mod factored_cubic;
