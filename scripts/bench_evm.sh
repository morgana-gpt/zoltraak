#!/usr/bin/env bash
# Run from the repository root after building the instrumented block example.
set -euo pipefail

usage() {
    echo 'Usage: bash scripts/bench_evm.sh [--max-ram-gib N] DIR [CORES/WORKERS ...]' >&2
    exit 2
}

ram=
budget=()
if [[ ${1:-} == --max-ram-gib ]]; then
    [[ ${2:-} =~ ^[1-9][0-9]{0,6}$ ]] || usage
    ram=$2
    previous=$(ulimit -Sv)
    if [[ $previous != unlimited ]] && (( previous < ram * 1024 * 1024 )); then
        ram=$((previous / 1024 / 1024))
        echo "Existing address space limit reduces the budget to $ram GiB." >&2
        (( ram )) || exit 0
    fi
    budget=(--max-ram-gib "$ram")
    shift 2
fi
[[ $# -gt 0 && -d $1 ]] || usage
work=$1
shift
(( $# )) || set -- 4/4 12/12 24/24 24/12
for pair in "$@"; do
    [[ $pair =~ ^[1-9][0-9]*/[1-9][0-9]*$ ]] || usage
done

bench="${CARGO_TARGET_DIR:-target}/release/examples/prove_cost"
[[ -x $bench ]] || { echo "Build the benchmark first. Missing $bench" >&2; exit 1; }
revision=8fcd4bda8ce4d55c9d69cbc10af486edab329342
base="https://raw.githubusercontent.com/0xPolygonHermez/zisk-eth-client/$revision"
while IFS=, read -r file rest; do
    [[ $file == file || -f "$work/$file" ]] && continue
    required=${rest##*,}
    [[ $required =~ ^[1-9][0-9]*$ ]] || { echo "Missing RAM estimate for $file" >&2; exit 1; }
    if [[ -n $ram ]] && (( required > ram )); then continue; fi
    part=$(mktemp -- "$work/.download.XXXXXXXX")
    trap 'rm -f -- "$part"' EXIT
    curl --fail --location --retry 3 --output "$part" \
        "$base/bin/guests/stateless-validator-reth/inputs/$file"
    mv -- "$part" "$work/$file"
    trap - EXIT
done < docs/benchmarks/evm/inputs.csv

export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
run_pass() (
    # Limit the benchmark child without changing the calling shell.
    if [[ -n $ram ]]; then
        ulimit -Sv "$((ram * 1024 * 1024))"
        export GLIBC_TUNABLES="$GLIBC_TUNABLES:glibc.malloc.arena_max=8"
    fi
    export RAYON_NUM_THREADS="$cores"
    exec taskset -c "0-$((cores-1))" "$bench" 2 fresh --witness-workers "$workers" \
        --mainnet "$work" "${budget[@]}" "$@"
)

results=$(mktemp -d "$work/results.XXXXXXXX")
echo "Results in $results" >&2
for pair in "$@"; do
    cores=${pair%/*}
    workers=${pair#*/}
    echo "$cores physical cores, $workers witness workers" >&2
    prefix="$results/${cores}c${workers}w"
    run_pass > "$prefix-forward.csv"
    [[ -s "$prefix-forward.csv" ]] || exit 0
    run_pass --reverse > "$prefix-reverse.csv"
    python3 scripts/summarize_proofs.py "$prefix-forward.csv" "$prefix-reverse.csv"
    python3 scripts/summarize_proofs.py --phases "$prefix-forward.csv" "$prefix-reverse.csv"
done
