#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
out=${1:?provide a new output directory}
mkdir "$out"
export RUSTFLAGS="-C target-cpu=native"
cargo test --release --locked
cargo build --release --locked
run_case() {
    local n=$1 threads=$2 repeats=$3 seed=$4
    local file="$out/n$n-t$threads-s$seed.jsonl"
    taskset -c "0-$((threads-1))" target/release/permutation-bench "$n" "$threads" 2 "$repeats" "$seed" >"$file.tmp"
    mv "$file.tmp" "$file"
    python3 summarize.py "$file"
}
for n in 12 16 18 20; do run_case "$n" 8 10 57; done
run_case 20 8 5 123
run_case 20 16 5 57
run_case 20 1 5 57
