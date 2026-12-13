#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
unset PCS_TRACE RAYON_NUM_THREADS FLOCK_ZC_TIMING
D=raw
for t in 1 10; do
  for lc in 12 16; do
    stem="$D/hashcaster2_${lc}_${t}"
    RAYON_NUM_THREADS=$t python3 ../rss.py "$stem.rss.json" target/release/hashcaster2-measure $lc $t >"$stem.json" 2>"$stem.err"
    echo "done $stem"
    for z in ag rs; do
      stem="$D/flock_${z}_${lc}_${t}"
      RAYON_NUM_THREADS=$t PCS_TRACE=1 python3 ../rss.py "$stem.rss.json" ../target/release/flock --log-count $lc --repeats 7 --zerocheck $z >"$stem.json" 2>"$stem.err"
      echo "done $stem"
    done
  done
done
echo ALLDONE
