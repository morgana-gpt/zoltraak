#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RAYON_NUM_THREADS PCS_TRACE FLOCK_ZC_TIMING
for t in 1 10; do
  for n in 16 256; do
    for m in baseline cut-rmfe16 cut-rs64 cut-flock public-rmfe16 public-rs64 public-flock; do
      stem="raw/${m}_${n}_${t}"
      RAYON_NUM_THREADS=$t PCS_TRACE=1 python3 ../keccak-comparison/rss.py "$stem.rss.json" target/release/hybrid $m $n $t 7 >"$stem.json" 2>"$stem.err"
      echo "done $stem"
    done
  done
done
