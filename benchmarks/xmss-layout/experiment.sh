#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RAYON_NUM_THREADS PCS_TRACE
mkdir -p raw
cargo build --offline --release --locked >raw/build.log 2>&1
for n in 176 256 1300 1400; do
  python3 ../keccak-comparison/rss.py raw/$n.rss.json target/release/xmss-layout $n 10 7 >raw/$n.json 2>raw/$n.err
done
