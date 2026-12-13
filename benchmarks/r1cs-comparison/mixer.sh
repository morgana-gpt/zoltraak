#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset RAYON_NUM_THREADS PCS_TRACE FLOCK_ZC_TIMING
D=raw
B=target/release
for t in 1 10; do
  for lc in 12 16; do
    for b in rs64 rmfe16; do
      stem="$D/ours_${b}_${lc}_${t}"
      python3 ../keccak-comparison/rss.py "$stem.rss.json" $B/boolean --log-count $lc --rounds 32 --repeats 7 --threads $t --backend $b --bare --profile >"$stem.json" 2>"$stem.err"
      echo "done $stem"
    done
    for z in ag rs; do
      stem="$D/flock_${z}_${lc}_${t}"
      RAYON_NUM_THREADS=$t PCS_TRACE=1 python3 ../keccak-comparison/rss.py "$stem.rss.json" $B/flock_boolean --log-count $lc --rounds 32 --repeats 7 --zerocheck $z >"$stem.json" 2>"$stem.err"
      echo "done $stem"
    done
  done
done
