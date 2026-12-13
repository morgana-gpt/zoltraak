#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
zsh prepare.sh
cargo run --release --locked --offline --features standalone --bin config >raw/config.log 2>raw/config-build.log
cargo build --release --locked --offline --features standalone --bin boolean --bin flock_boolean >raw/mixer-build.log 2>&1
cargo build --release --locked --offline --features adapter --bin hybrid >raw/hybrid-build.log 2>&1
cargo build --release --locked --offline --features adapter --bin ram >raw/ram-build.log 2>&1
awk '$2 == "const" && $3 == "PRODUCT_DEGREE:" {gsub(/;/, "", $6); print $6}' ../../src/verifier/rs64.rs >raw/rs64_product_degree
test -s raw/rs64_product_degree
