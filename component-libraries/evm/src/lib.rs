#![doc = include_str!("../README.md")]

mod backend;
mod boundary;
mod channels;
mod frames;
mod hot;
mod memory;
mod storage;

// Generated code invokes the advice adapters by their module paths.
#[doc(hidden)]
pub mod hints;
pub mod workers;

pub use backend::{Address, Coordinator, EvmState, Word};
pub use boundary::{Boundary, Catalog};
pub use frames::{FrameInfo, Frames, Outcome};
pub use hot::{Context, HOT_WIDTHS, Hot};
pub use memory::{Ram, Rom, Stack};
pub use storage::{Kv, Slot, Table};
pub use workers::RESOURCES;

use rcs::dsl::build::{AffineUN as Wire, Builder, CallConvention, Config};

/// A program can also supply a custom configuration using the same channel
/// convention. Worker dispatch uses the default 64-bit registry index width.
pub struct Evm;
impl Evm {
    /// First byte of an external entry tuple. The following 64 bits are
    /// the target ID, then the component's tightly packed argument lanes.
    pub const CALL_TAG: u8 = channels::Channel::Call as u8;
}
impl Config for Evm {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}
impl CallConvention for Evm {
    fn call_tuple(
        b: &mut Builder<Self>,
        target: Wire,
        args: &[Wire],
        results: &[Wire],
    ) -> Vec<Wire> {
        let tag = channels::Channel::Call.tag(b);
        [&[tag, target][..], args, results].concat()
    }
}

#[cfg(test)]
mod tests;
