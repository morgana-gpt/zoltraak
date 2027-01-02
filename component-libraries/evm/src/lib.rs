#![doc = include_str!("../README.md")]
// Rustdoc evaluates the blanket WordStorage impl from rcs on this nightly.
#![cfg_attr(doc, feature(gca_const_items, gca_min_const_items))]
#![cfg_attr(doc, allow(incomplete_features))]

extern crate self as evm;

pub mod account;
mod backend;
pub mod block;
mod boundary;
pub mod bytes;
mod calls;
mod channels;
mod clock;
pub mod code;
mod environment;
mod frames;
mod hot;
pub mod keccak;
pub mod logs;
mod memory;
mod opcode;
pub mod precompile;
pub use precompile::Precompile;
pub mod opcodes;
mod storage;
pub mod transaction;
pub mod trie;

// Generated code invokes the advice adapters by their module paths.
#[doc(hidden)]
pub mod hints;
pub mod workers;

pub use backend::{Address, Coordinator, EvmState, Word};
pub use boundary::{Boundary, Catalog};
pub use bytes::copy::COPIES;
pub use bytes::{ByteView, DataKind, MemoryRange, ReturnData};
pub use calls::Forwarded;
pub use clock::{Clock, Clocked, TailOnly, clocked, tail_only};
pub use code::{CodeLoader, CodeReader};
pub use environment::{BlockEnvironment, BlockField, TxEnvironment, TxField};
pub use frames::{FrameInfo, Frames, Outcome};
pub use hot::{Context, HOT_WIDTHS, Hot};
pub use memory::{Ram, Rom, Stack, WriteOnceRom};
pub use opcode::{Handoff, OpcodeRunner};
/// Fixed-width DSL handle for a lane of an EVM circuit.
pub use rcs::dsl::build::AffineU as Bits;
pub use rcs::dsl::build::opcode;
pub use storage::{Kv, Slot, Table};
pub use workers::RESOURCES;

use rcs::dsl::build::{
    AffineUN as Wire, Builder, ComponentIds, Config, component_registry, custom,
};

// All 256 byte IDs are pinned by OPCODES. Workers receive free IDs from
// the enclosing registry, alongside the runner's own entries and handlers.
component_registry!(pub(crate) EXECUTION_CORE: [
    ...opcodes::OPCODES, ...precompile::PRECOMPILES, ...RESOURCES, ...code::IMAGES, ...keccak::HASHING,
    opcodes::arithmetic::power, opcodes::arithmetic::power_done, logs::data_step,
    custom::keccak, custom::mul256, opcodes::gas::call_expansion,
]);
component_registry!(pub EXECUTION: [...EXECUTION_CORE, ...COPIES]);

/// A program can also supply a custom configuration using the same channel
/// convention. Worker dispatch uses 64-bit dispatch IDs.
pub struct Evm;
impl Evm {
    /// First byte of an external entry tuple. The following 64 bits are
    /// the target ID, then the component's tightly packed argument lanes.
    pub const CALL_TAG: u8 = channels::Channel::Call as u8;

    /// Reuse the EVM dispatch convention with an application-owned configuration.
    pub fn accept<C: Config>(b: &mut Builder<C>, ids: ComponentIds<'_>, args: &[Wire]) -> Wire {
        if let Some(id) = ids.single() {
            return b.constant(C::COMPONENT_ID_BITS, &[id as u64]);
        }
        hot::accept_opcode(b, ids, args)
    }

    pub fn call_tuple(
        b: &mut Builder<impl Config>,
        target: Wire,
        args: &[Wire],
        results: &[Wire],
    ) -> Vec<Wire> {
        let tag = channels::Channel::Call.tag(b);
        [&[tag, target][..], args, results].concat()
    }
}

/// Give a runner the EVM's word widths, dispatch checks and tuple layout.
/// Implement `OpcodeRunner` or `TransactionRunner` separately to choose how
/// execution resumes. Programs that need extra dispatch checks can delegate
/// to [`Evm::accept`] and [`Evm::call_tuple`] in a manual implementation.
///
/// ```
/// struct Runner;
/// evm::impl_evm_config!(Runner);
/// ```
#[macro_export]
macro_rules! impl_evm_config {
    ($runner:ty) => {
        const _: () = {
            use ::rcs::dsl::build::{AffineUN, Builder, CallConvention, ComponentIds, Config};

            impl Config for $runner {
                type Metadata = ();
                const WORD_BITS: usize = 64;
                const COMPONENT_ID_BITS: usize = 64;
                const FIELD_BITS: usize = 128;
            }

            impl CallConvention for $runner {
                fn accept(
                    b: &mut Builder<Self>,
                    ids: ComponentIds<'_>,
                    args: &[AffineUN],
                ) -> AffineUN {
                    $crate::Evm::accept(b, ids, args)
                }

                fn call_tuple(
                    b: &mut Builder<Self>,
                    target: AffineUN,
                    args: &[AffineUN],
                    results: &[AffineUN],
                ) -> ::std::vec::Vec<AffineUN> {
                    $crate::Evm::call_tuple(b, target, args, results)
                }
            }
        };
    };
}

impl_evm_config!(Evm);

#[cfg(test)]
mod tests;

#[cfg(doctest)]
#[doc = include_str!("../OPCODES.md")]
mod opcode_guide {}

#[cfg(doctest)]
#[doc = include_str!("../CONTROLLER.md")]
mod controller_guide {}
