#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RAYON_NUM_THREADS PCS_TRACE
mkdir -p raw
cargo build --offline --release --locked --bin xmss-layout >raw/domain-build.log 2>&1
for n in 176 1400; do
  python3 ../keccak-comparison/rss.py raw/domain-$n.rss.json target/release/xmss-layout $n 10 7 domain >raw/domain-$n.json 2>raw/domain-$n.err
done
