#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RAYON_NUM_THREADS PCS_TRACE FLOCK_ZC_TIMING
for t in 1 10; do
  for n in 4096 65536; do
    for m in rmfe16 rs64 flock; do
      stem="raw/ram-${m}_${n}_${t}"
      RAYON_NUM_THREADS=$t PCS_TRACE=1 python3 ../keccak-comparison/rss.py "$stem.rss.json" target/release/ram $m $n $t 7 >"$stem.json" 2>"$stem.err"
      echo "done $stem"
    done
  done
done
