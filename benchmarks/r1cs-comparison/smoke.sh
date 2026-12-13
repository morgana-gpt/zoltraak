#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
mkdir -p raw/smoke
for m in baseline cut-rmfe16 cut-rs64 cut-flock public-flock public-rmfe16 public-rs64; do
  echo "$m"
  RAYON_NUM_THREADS=10 PCS_TRACE=1 target/release/hybrid $m 16 10 0 >raw/smoke/$m.json 2>raw/smoke/$m.err || tail -8 raw/smoke/$m.err
done
