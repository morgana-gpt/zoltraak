//! Experimental word-first chiplet transport, separate from the v14 verifier.
//!
//! These modules establish word-affine transport and its public layouts.
//! They do not yet implement a complete chiplet execution protocol.
pub mod and64;
pub mod bit_bridge;
pub mod challenge;
pub mod matrix;
pub mod protocol;
pub mod relations;
pub mod rs64_field;
pub mod tiling;
pub mod word_opening;
