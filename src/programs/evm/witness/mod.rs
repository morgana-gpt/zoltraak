//! Shared machinery for constructing EVM component witnesses.
//!
//! Resource histories and owned packets come from actual component execution.
//! These primitives do not by themselves implement a complete block generator.
pub mod execute;
pub mod inputs;
pub mod message;
pub mod provider;
pub mod provider_deferred;
pub mod resources;
pub mod root;
