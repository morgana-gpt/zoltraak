#![feature(generic_const_items, gca_const_items, gca_min_const_items)]
#![allow(incomplete_features)]

//! Runtime interfaces for compiled witness generation.

pub mod uint;
pub use uint::U;
pub mod allocation;
pub mod discovery;
pub mod distribution;

#[cfg(feature = "legacy-dsl")]
mod legacy;
#[cfg(feature = "legacy-dsl")]
pub use legacy::{NativeError, NativeHost, cached, scheduler};

#[cfg(all(feature = "field", not(feature = "fast-field")))]
pub use leanvm_verifier::{E, K};
#[cfg(feature = "fast-field")]
pub use primitives::field::{F64 as K, F128 as E};

#[cfg(feature = "keccak")]
pub fn keccak_f_frame(input: [u64; 25]) -> [u64; 50] {
    let mut output = input;
    tracing::info_span!("Keccak evaluation").in_scope(|| keccak256::keccak_f(&mut output));
    let mut frame = [0; 50];
    frame[..25].copy_from_slice(&output);
    frame[25..].copy_from_slice(&input);
    frame
}
