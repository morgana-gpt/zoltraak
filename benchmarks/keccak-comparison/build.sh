#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
zsh prepare.sh
cargo run --release --locked --offline --bin config >raw/config.log 2>raw/config-build.log
cargo build --release --locked --offline --bin tiled --bin flock >raw/build.log 2>&1
shasum -a 256 target/release/{tiled,flock} configs/*.toml target/flock-encoder/{common,keccak}.rs >raw/sha256.txt
