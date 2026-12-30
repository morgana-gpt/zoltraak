pub use rcs::{E, K, Error, ErrorPath, ErrorType, Result};
mod word_chiplets {
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/matrix.rs"]
pub mod matrix;
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/tiling.rs"]
pub mod tiling;
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/primary.rs"]
pub mod primary;
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/dyadic.rs"]
pub mod dyadic;
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/functional.rs"]
pub mod functional;
#[path = "/home/codex/work/lean-agents/word-chiplet-tiling/src/word_chiplets/dyadic_checks.rs"]
mod dyadic_checks;
}
