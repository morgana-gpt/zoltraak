//! Start with [`build`] for affine components, witness generation and V-SPARK.
//! Both builders use the same registry to resolve component IDs.

pub mod build;
#[doc(hidden)]
pub mod registry;

/// Word-based compiler and interpreter used by existing proof programs.
#[cfg(feature = "legacy-dsl")]
pub mod legacy;

// Preserve the original rcs::dsl::{Builder, Program, typed, ...} paths.
#[cfg(feature = "legacy-dsl")]
#[doc(hidden)]
pub use legacy::*;
