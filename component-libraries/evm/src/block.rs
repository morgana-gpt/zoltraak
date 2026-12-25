//! Mainnet Osaka execution block validation.
use crate::{
    BlockEnvironment, Clock, Clocked, TailOnly, Wire,
    account::narrow,
    bytes::is_zero,
    channels::*,
    transaction::{Buffer, rlp},
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, component, component_registry, custom::mul256,
    helpers::*, id, primitives::*,
};

pub mod body;
pub mod fees;
pub mod header;
pub mod requests;
pub use header::Header;
