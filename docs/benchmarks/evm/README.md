# Ethereum Osaka benchmark

[Two-page PDF](zkEVM-Osaka.pdf) · [Throughput and phases](throughput.csv) ·
[Per block](blocks.csv) · [Raw trials](trials.csv) · [Input manifest](inputs.csv)

One AMD EPYC 7443P processed 15 mainnet blocks containing 4,532 transactions
and 445,399,117 execution gas. Each selected physical core ran one hardware
thread. The witness workers share those cores with the prover. All 240 timed
proofs and 120 warm-ups verified.

| Physical cores | Witness workers | Sustained MGas/s | Mean | Median | Worst | Best |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 2.127 | 2.127 | 2.080 | 1.705 | 2.681 |
| 12 | 12 | 4.702 | 4.647 | 4.633 | 3.615 | 5.998 |
| 24 | 24 | 6.252 | 6.135 | 6.024 | 4.692 | 8.010 |
| 24 | 12 | 6.301 | 6.167 | 6.033 | 4.694 | 8.098 |

The timer starts with witness generation and includes statement setup, packing
and proving. It excludes key construction, input decoding, I/O, serialization
and verification. Use the `Block to proof` column in milliseconds.
`pipeline_ms` also includes verification. Only execution gas counts.

Each process builds one key. With fresh buffers for each block it runs one
warm-up pass (trial 0) and two timed passes. A second process repeats this in
reverse block order. The per-block rate divides gas used by the mean of four
elapsed times. Mean, median, worst and best describe those 15 rates in MGas/s.
Sustained throughput divides all measured gas by total measured time.

## Recompute the tables

From the repository root, run with Python 3.10 or newer. The combined CSV
adds the physical core count, witness worker count and run number to the
harness output. The phase summary removes overlap between nested timers.
`Rest` includes witness generation, packing, setup and remaining prover work
when reporting end-to-end shares. The prover-only columns use only proof time.

```sh
python3 scripts/summarize_proofs.py docs/benchmarks/evm/trials.csv
python3 scripts/summarize_proofs.py --phases docs/benchmarks/evm/trials.csv
```

## Run the benchmark

Use the [root build instructions](../../../README.md#prove-and-verify-a-mainnet-block)
through witness code generation. Build the instrumented example in the same
shell. Fetch the [pinned ZisK reth inputs](https://github.com/0xPolygonHermez/zisk-eth-client/tree/8fcd4bda8ce4d55c9d69cbc10af486edab329342/bin/guests/stateless-validator-reth/inputs).
The harness checks each SHA-256 digest before decoding and checks the parent
and child hashes, block number, transaction count and gas against the manifest.

```bash
set -euo pipefail
manifest=examples/evm_block/Cargo.toml
cargo build --release --locked --manifest-path "$manifest" --features timings --example prove_cost
bench="$CARGO_TARGET_DIR/release/examples/prove_cost"
work=$(mktemp -d)
revision=8fcd4bda8ce4d55c9d69cbc10af486edab329342
base="https://raw.githubusercontent.com/0xPolygonHermez/zisk-eth-client/$revision"
tail -n +2 docs/benchmarks/evm/inputs.csv | while IFS=, read -r file rest; do
    curl --fail --location --retry 3 --output "$work/$file" \
        "$base/bin/guests/stateless-validator-reth/inputs/$file"
done
```

On the measurement host, CPUs 0 through 23 belong to different physical
cores. Check `lscpu -e=CPU,CORE,SOCKET` and adapt the CPU lists on other hosts.
Run on an idle machine. The largest process used about 33.3 GiB of resident memory.

```bash
export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
for pair in 4/4 12/12 24/24 24/12; do
    cores=${pair%/*}
    workers=${pair#*/}
    echo "$cores physical cores, $workers witness workers"
    export RAYON_NUM_THREADS="$cores"
    prefix="$work/${cores}c${workers}w"
    cmd=(taskset -c "0-$((cores-1))" "$bench" 2 fresh --witness-workers "$workers" --mainnet "$work")
    "${cmd[@]}" > "$prefix-forward.csv"
    "${cmd[@]}" --reverse > "$prefix-reverse.csv"
    python3 scripts/summarize_proofs.py "$prefix-forward.csv" "$prefix-reverse.csv"
    python3 scripts/summarize_proofs.py --phases "$prefix-forward.csv" "$prefix-reverse.csv"
done
```

## Gas-normalized costs

[Operation costs](costs.csv) · [Transaction initialization](transactions.csv)

All rates here use 12 cores and 12 witness workers. Lower ns/gas means less
wall time for a unit of gas. Two columns separate proving alone from witness
generation through proof completion.

* The 20 **measured signed blocks** divide wall time by total header gas.
  Setup, loop control and supporting instructions contribute to that rate.
* **Opcode and precompile estimates** allocate phase time to work observed in
  the 15 blocks. The denominator is the operation's own gross charge before
  refunds, excluding faults and child execution. Blank rates mark zero base
  gas or no successful observation. Account-access estimates that include
  code loading overlap the ordinary opcode rows.
* **Signed initialization** covers work before launching the destination.
  The primary denominator is intrinsic gas. The transaction table also gives
  time per transaction and rates against base gas and whole-block gas.

The estimates use three calibration blocks totaling 39,013,696 gas. On the
other 12 blocks, median absolute error in predicted whole-block time was 2.72%
and the maximum was 12.10%. Individual operation errors can be larger.

The following example selects the MLOAD workload, a signed block using
11,997,360 gas. The summary converts mean milliseconds to ns/gas by dividing
by that gas value and multiplying by 1,000,000. Use `Block prover` for proving alone
or `Block to proof` for the full interval. The generator also accepts
`--memory-growth` and `--memory-steps` after a new output directory for
the word-growth cases.

```bash
cargo build --release --locked --manifest-path "$manifest" --features timings --example opcode_cases
cases=$(mktemp -d)
"$CARGO_TARGET_DIR/release/examples/opcode_cases" "$cases"
read -r stem parent child reference < <(grep '^mload ' "$cases/cases")
for run in 1 2; do
    RAYON_NUM_THREADS=12 taskset -c 0-11 "$bench" 2 fresh --witness-workers 12 \
        "$parent" "$child" "$cases/$stem.rlp" "$cases/$stem.json" "$reference" > "$cases/$run.csv"
done
python3 scripts/summarize_proofs.py "$cases/1.csv" "$cases/2.csv"
```

For a single block, pass the same parent hash, child hash, block, witness
and `-` to `prove_cost`. Set `EVM_BLOCK_CAPTURE_DIR` to a new directory to
save the verified warm-up proof and program statistics outside the timer.
Two more examples isolate stages. `witness_cost` takes a trial count and
block/witness pairs. `verify_cost` takes a trial count and parent/child/proof
triples. The `memory_growth` and `memory_fees` examples report word-access
patterns and fee accounting for verified inputs. Build these examples with
the same `timings` feature.
