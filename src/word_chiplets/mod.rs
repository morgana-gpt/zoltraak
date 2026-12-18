//! Experimental word-first chiplet transport, separate from the v14 verifier.
//!
//! These modules establish word-affine transport and its public layouts.
//! They do not yet implement a complete chiplet execution protocol.
pub mod add64;
pub mod and64;
pub mod bit_bridge;
pub mod boolean_gkr;
pub mod challenge;
pub mod code_byte;
pub mod dyadic;
pub mod functional;
pub mod mask64;
pub mod matrix;
pub mod narrow21;
pub mod permutation;
pub mod primary;
pub mod protocol;
pub mod raw_gkr;
pub mod relations;
pub mod rs64_field;
#[cfg(feature = "word-chiplets-baseline")]
pub mod shift64;
pub mod tiling;
mod weight_table;
pub mod word_opening;
