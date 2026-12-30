# Ethereum Osaka benchmark

[Two-page PDF](zkEVM-Osaka.pdf) · [Throughput and phases](throughput.csv) ·
[Per block](blocks.csv) · [Raw trials](trials.csv) · [Input manifest](inputs.csv) ·
[Mainnet comparison](opcode-results.md) · [Signed workloads](opcode-workloads.md)

One AMD EPYC 7443P processed 15 mainnet blocks containing 4,532 transactions
and 445,399,117 execution gas. Each selected physical core ran one hardware
thread. The witness workers share those cores with the prover. All 240 timed
proofs and 120 warm-ups verified.

| Physical cores | Witness workers | Sustained MGas/s | Mean | Median | Worst | Best |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 2.180 | 2.166 | 2.096 | 1.697 | 3.202 |
| 12 | 12 | 4.807 | 4.718 | 4.643 | 3.587 | 6.982 |
| 24 | 24 | 6.389 | 6.220 | 6.275 | 4.546 | 9.214 |
| 24 | 12 | 6.446 | 6.285 | 6.291 | 4.559 | 9.318 |

The timer starts with witness generation and includes statement setup, packing
and proving. It excludes key construction, input decoding, I/O, serialization
and verification. Use the `Block to proof` column in milliseconds.
`pipeline_ms` also includes verification. Only execution gas counts.

Each process loads one prepared key. With fresh buffers for each block it runs one
warm-up pass (trial 0) and two timed passes. A second process repeats this in
reverse block order. The per-block rate divides gas used by the mean of four
elapsed times. Mean, median, worst and best describe those 15 rates in MGas/s.
Sustained throughput divides all measured gas by total measured time.
To express it in ns/gas, divide 1,000 by the MGas/s rate. On 12 cores
that gives 208.0 ns/gas. Only five of the 15 blocks came in below that
rate. The median block took 215.4 ns/gas. The combined rate weights
each block by the gas it uses.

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

The measured Linux build uses the pinned toolchain, native CPU instructions,
ThinLTO and a prepared key. From the repository root, build the proof benchmark
and signed workload generator. Repeat the generation step when changing the
program. This example uses one compiler job to limit memory demand. The
benchmark host used eight. Compiler concurrency is independent of the number
of proof workers.

```bash
export RUSTFLAGS="-C target-cpu=native"
export CARGO_BUILD_JOBS=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo xtask inc-build evm_block --regenerate -- --features timings,generated-vspark \
    --example prove_cost --example opcode_cases
bench="$CARGO_TARGET_DIR/release/examples/prove_cost"
work=$(mktemp -d)
```

Choose a memory budget or run the full benchmark. The [Linux runner](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/scripts/bench_evm.sh#L34-L73)
uses curl to fetch missing [pinned ZisK reth inputs](https://github.com/0xPolygonHermez/zisk-eth-client/tree/8fcd4bda8ce4d55c9d69cbc10af486edab329342/bin/guests/stateless-validator-reth/inputs).
The benchmark verifies the SHA-256 digest before decoding each file, then checks
both header hashes, block number, transaction count and gas. Each invocation
saves both orders in a new results directory and prints the throughput and
phase summaries.

### Limit benchmark memory

For a 16 GiB benchmark budget with four cores and four witness workers, run

```bash
bash scripts/bench_evm.sh --max-ram-gib 16 "$work" 4/4
```

Enter a whole number of GiB and leave room for the OS. The launcher limits
each benchmark process's virtual address space with `ulimit -v`, respects
tighter limits and caps glibc at eight allocation arenas. The budget applies
after compilation. The benchmark's own `--max-ram-gib` option selects inputs.
Use the launcher to enforce the process limit.

| Budget in GiB | Blocks | Execution gas per pass |
| ---: | ---: | ---: |
| Below 16 | 0 | 0 |
| 16–23 | 4 | 30,289,178 |
| 24–31 | 8 | 99,247,084 |
| 32–39 | 10 | 167,491,934 |
| 40–47 | 12 | 274,570,701 |
| 48 and above | 15 | 445,399,117 |

The [manifest](inputs.csv) assigns each block a conservative `min_ram_gib`
based on the resident memory observed during a fresh pass with 24 cores and
24 workers. Actual use varies with the host and allocator. Both orders use
the same subset. Skipped blocks require no download or decoding. The runner
reports skipped heights, block count and gas per pass on stderr. When nothing
fits it exits successfully before key construction. Report subset rates with
their block counts and gas totals.

### Full benchmark

For the published workload, omit the budget. Its largest process used
32.1 GiB of resident memory. Run on an idle machine.

```bash
bash scripts/bench_evm.sh "$work"
```

The default configurations are 4/4, 12/12, 24/24 and 24/12. The first number
selects consecutive CPUs starting at zero with `taskset`. The second sets
the number of witness workers. Check `lscpu -e=CPU,CORE,SOCKET` to ensure
those CPUs belong to different physical cores. Pass one or more configurations
after the directory to run just those configurations.

## Signed opcode benchmarks

[Workload results](opcode-workloads.md) · [Paired runs](opcode-blocks.csv) ·
[ADD and SHL at fixed gas](shift-sweep.csv)

Each row measures a whole signed block on 12 physical cores with 12 witness
workers. Lower ns/gas means less time. A row includes helper instructions,
loop control, gas for transaction setup and any calls made by the payload.
Both builds use identical inputs and divide elapsed time by total gas used.

The following example selects the MLOAD workload, a signed block using
11,997,360 gas. Convert the mean time in milliseconds to ns/gas by
multiplying by 1,000,000 and dividing by the gas used. Use `Block prover` for proving alone
or `Block to proof` for the full interval. The generator also accepts
`--memory-growth` and `--memory-steps` after a new output directory for
the word-growth cases. To reproduce a different row, use the `suite` value
with a leading `--` as the generator option. Omit the option for `signed`.
Select the exact case name from the resulting `cases` file.

```bash
export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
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
the same `timings,generated-vspark` features.

### Matched data loads and copies

Generate these signed blocks in a separate directory. The following example
runs a 128-byte copy at source lane 2 and destination lane 1 with each opcode.

```bash
windows=$(mktemp -d)
"$CARGO_TARGET_DIR/release/examples/opcode_cases" "$windows" --data-windows
args=()
for op in cc rt mc; do
    read -r stem parent child reference < <(grep "^$op-128-21 " "$windows/cases")
    args+=("$parent" "$child" "$windows/$stem.rlp" "$windows/$stem.json" "$reference")
done
RAYON_NUM_THREADS=12 taskset -c 0-11 "$bench" 2 fresh --witness-workers 12 \
    "${args[@]}" > "$windows/trials.csv"
```

Each block runs one signed transaction. The default loop executes 196,608
events. Use the exact `events` and `gas` in `blocks.csv` for each row. Discard
trial zero. Divide `Block to proof` in milliseconds by events and multiply
by 1,000 for µs per loop event, or divide by gas and multiply by 1,000,000
for ns/gas. Both include setup, operand pushes and loop control. Verification
is timed separately.

* `cd-352` and `ml-352` compare CALLDATALOAD and MLOAD at byte 352. Both
  run in a child with prepaid memory. `vary` cycles through in-bounds offsets.
  Suffixes `-288` and `-576` change the number of 512-event iterations.
  The `not-` controls replace the load with NOT at the same gas charge.
* `cc`, `rt` and `mc` compare CALLDATACOPY, RETURNDATACOPY and MCOPY.
  Each case calls the identity precompile once to populate returndata.
  In `cc-128-21`, 128 is the byte count. The first digit of 21 is added
  to source byte 352. The remaining digits give the destination byte.
  For two-digit source lanes the separator is `x`. For example,
  `cc-35-31x30` copies 35 bytes from byte 383 to byte 30.
  The ranges are disjoint. `00` aligns both ends.
  Length zero measures the loop and opcode setup without moving any bytes.
  The aligned 32-byte cases also run for 288 and 576 iterations to check
  how crossing a power-of-two boundary in the packed proof affects timing.
* The longer runs use the same code at about 12 MGas per block. The final
  suffix gives the iteration count, `-2906` for loads, `-1554` for 32-byte
  copies, `-1295` for 64-byte copies and `-972` for 128-byte copies.
* `root-` reads a signed transaction directly. Its physical alignment also
  depends on the transaction envelope. `tail-` exposes only 661 of the
  parent's 672 bytes. `tail-cc` starts one byte too late for a full copy
  and `pad` starts at the end of the input. Both use destination zero.
  `max` loads at offset 2²⁵⁶ − 1.

### Inspect the circuit without compiling the witness

Print the component layouts from the DSL to check an edit before building
the full example. This uses the current checkout and requires no generated
crates or prepared keys.

```bash
cargo run --locked --manifest-path component-libraries/evm/Cargo.toml --example area > paths.csv
```

Each row describes one physical path. `choices` records the decisions
in order (T for true, F for false). The [tuple columns](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/component-libraries/evm/examples/area.rs#L14-L37) count sends and receives. Witness storage rounds up separately to a 64-bit word per
invocation. Multiply by the path counts from the matching block proof for
executed totals. A sum across registry rows alone gives every path equal weight.
