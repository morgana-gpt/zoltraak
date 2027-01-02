//! Stateless envelope processing. Input images live in the raw ROM
//! catalogue and have their own indices independent of executable images.
use crate::{
    Bits, Boundary, Clock, Clocked, Coordinator, EvmState, TailOnly, Wire, clocked,
    hot::Registers,
    keccak::{Chunk, Keccak256},
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, Lanes, U, advice, component, component_registry,
    helpers::*, id, primitives::*, scoped,
};

pub mod admission;
pub mod authorization;
pub mod blobs;
pub mod buffer;
pub mod engine;
pub mod envelope;
pub mod intrinsic;
pub mod receipt;
pub mod rlp;
pub use admission::{Admission, Available};
pub use buffer::Buffer;
pub use engine::{ENGINE, Executed, Settlement, TransactionRunner};
pub use envelope::Envelope;
use rlp::Range;
component_registry!(pub TRANSACTIONS: [...rlp::READER,...buffer::BUFFERS,...envelope::ENVELOPES,
    ...authorization::AUTHORIZATIONS,...intrinsic::INTRINSIC,...blobs::BLOBS,...admission::ADMISSION]);
