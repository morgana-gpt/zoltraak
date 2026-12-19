//! Generic internal Osaka execution/advice stage of EVM witness generation.
//! Native execution is not RCS proof authority.
mod db;
pub mod execution;
pub mod input;
mod phase;
mod resource_advice;
mod trace;
