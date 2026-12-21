//! The complete example program, independent of its generated witness crate.
pub mod call;
pub mod components;
mod config;
mod program;
mod state;

pub use components::root;
pub use config::ProgramConfig;
pub use program::{build, inputs};
pub use state::ProgramState;
