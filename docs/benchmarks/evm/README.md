# Ethereum Osaka benchmark

[Two-page PDF](zkEVM-Osaka.pdf) · [Throughput and phases](throughput.csv) ·
[Per block](blocks.csv) · [Raw trials](trials.csv) · [Input manifest](inputs.csv) ·
[Before and after the opcode changes](opcode-results.md)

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

Choose a memory budget or run the full benchmark. The [Linux runner](../../../scripts/bench_evm.sh)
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

## Gas-normalized costs

[Earlier operation costs](costs.csv) · [Earlier transaction initialization](transactions.csv)

These two datasets describe the December 28 build. The [current comparison](opcode-results.md)
measures the combined opcode changes. The earlier attribution model has
not been refitted to the new program.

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

The [earlier 12-core comparison](data-windows.md) covers 168 signed cases,
12 controls and 15 mainnet blocks. The [area estimates](data-window-area.csv)
cover the subsequent circuit changes separately from the timed builds.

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

### Circuit sizes for individual operations

[Opcode area](opcode-area.csv) compares this revision with
`98100de1d90e6466cb11e81374ba63644a050a40`. These are allocated sizes.
The [paired mainnet runs](opcode-results.md) measure the changes together.

Run the following in each checkout to reproduce the underlying path layouts.

```bash
cargo run --locked --manifest-path component-libraries/evm/Cargo.toml --example area > paths.csv
```

Each term in the path columns names a component by its unique suffix and
gives its decisions in order after a slash. F means false and T means true.
A plus sign adds rows and a leading multiplier counts repeated calls.
Witness words round each row up to 64 bits. Tuple counts and widths sum both
permutation sides. The registry total counts each path exactly once to show
the fixed size tradeoff. It does not estimate a block's execution mix.

IDENTITY setup includes the input bounds calls. Input rows count the worker
and any backing word calls. The example combines setup, one input step,
loop completion and one chunk returned to the parent. It excludes dispatch,
frame settlement and all other unchanged caller work. Each return chunk
stops at the first word boundary or the requested length, whichever comes
first. Offset differences use source minus destination modulo 32.

SHL, SHR and SAR use the same 32 distance ranges and a saturating case.
Each shift keeps three variable bits. The high part determines how many
bits of the operand can still affect the answer. Every successful binary
operation overwrites the second operand in its existing stack access.

The following sizes are for the binary opcode family lowered in isolation.
The V-Spark estimate counts static declarations and slice payloads before
compiler pooling. The full block can share definitions with other families.
The final row repeats the three-bit design after the stack changes below.

| Variable shift bits | Binary paths including faults | Max Boolean bits per shift | Max witness words per shift | V-Spark bytes | Placements |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 16 | 3,138 | 68 | 67,066 | 1,016 |
| 4 | 64 | 1,717 | 37 | 192,160 | 2,797 |
| 3 | 112 | 1,462 | 33 | 363,336 | 5,987 |
| 2 | 208 | 1,207 | 29 | 536,450 | 8,330 |
| 3 with shared dispatch tick | 112 | 1,334 | 31 | 350,146 | 5,729 |

The getter rows include successful stack writes. CALLDATASIZE includes
the baseline bounds helper. Nested calls read the length from the input
view. Root calls use the transaction range, with zero length for creation.
RETURNDATASIZE reads the output view. Each scalar environment opcode
selects one of two shared paths, for transaction or block fields.

Storage rows include the whole successful handler. The CALL-family
examples enter ordinary bytecode without a value transfer. Only
DELEGATECALL needs the parent account, caller and value together. Its
entry saves 318 Boolean bits and three witness words. The successful
child return saves 65 bits and adds one word. The combined example
counts those two rows and excludes the child program and any copy work.

Copy examples include the opcode handler, one worker step and loop
completion. The destination is word-aligned, memory is already large
enough and the source contains the entire request. Source lanes are
byte offsets modulo 32. MCOPY uses distinct addresses and copies forward.
Image publication, instruction fetch and stack setup are excluded.
EXTCODECOPY setup counts the handler alone, including any calls it
issues. The cost of resolving the external account's code depends on
the image and whether it has already been loaded.

CODECOPY reads the original code bytes, including PUSH immediates. A
sealed image has zeroes in the unused lanes of its final word. A short
one-word fragment can still rotate into earlier bytes of that word,
so it retains a mask. MSTORE8 selects a single byte lane and merges the
low byte of the stack operand into RAM. The same path covers all 32 lanes.

The table below isolates the copy and store changes against their
immediate parent `9c01aa9085739658111d87285e3927e8aa3dca3f`. It counts
each path of the shared copy and store handlers, EXTCODECOPY and the
code-image worker once. V-Spark sizes use those four components lowered
together. They cannot be added directly to sizes from other groups.

| Metric | Before | After |
| --- | ---: | ---: |
| Paths | 123 | 123 |
| Boolean bits | 346,807 | 322,201 |
| Witness words | 8,049 | 7,641 |
| V-Spark bytes | 1,261,710 | 1,150,068 |
| Placements | 28,039 | 24,366 |

### Stack instructions

[Stack area by handler](stack-area.csv) isolates the three stack changes
from `fe81d1f0e290540c986f74b2f8d5208215d3a12b` to
`4f31d26bcb1d1154b6ecea41c440bc8a26b8d820`. Rows are sorted by estimated
Boolean bits saved. Each maximum includes the handler's fault paths.
All 33 handlers improve on both maximum Boolean bits and maximum witness
words. The fetch maximum covers the full handler, while the weighted
columns count just PUSH1 through PUSH32. Blank cells indicate missing
visit counts. SWAP alone contributes 36.0% of the estimated Boolean
savings and 47.8% of the estimated witness word savings.

POP checks the height and drops the slot without reading its value. DUP
and SWAP reuse the index computed by the underflow check. Each touches
two distinct slots at the dispatch step. SWAP writes the displaced word
back to the top in the same operation. All 16 depths share one success
path per family. The seven fault paths have unchanged sizes.

Lowering the ten POP, DUP and SWAP paths together reduces the V-Spark
description from 30,182 to 20,782 bytes and placements from 545 to 329.
The table weights each success path by the corresponding nonfault visits
in [the 15-block sample](costs.csv). It covers these handlers alone and
excludes instruction fetch. Witness words count 64-bit slots per row.

| Family | Visits | Boolean bits per visit | Witness words per visit | Scratch accesses per visit |
| --- | ---: | ---: | ---: | ---: |
| POP | 1,301,107 | 338 → 209 | 14 → 7 | 1 → 0 |
| DUP1–16 | 3,648,795 | 466 → 306 | 22 → 19 | 2 → 2 |
| SWAP1–16 | 2,345,964 | 771 → 304 | 36 → 19 | 4 → 2 |

Across 7,295,866 visits, the estimated reduction is 1,847,215,191 Boolean
bits (46.8%), 59,935,522 witness words (32.8%) and 5,993,035 scratch
accesses. These are counts of work, with no new wall-time measurements.

### Operand reads and result writes

This comparison runs from `3227614bee52d31bd99abfefaa9023b6f8e9706d`
to `a352529eee99e0937b48d6731157c07693188ec8`. Independent operand reads
share the dispatch tick. When an instruction has a synchronous result, the
deepest operand's read also writes its replacement. PUSH1 through PUSH32
save one tick on both initial and repeated fetches. A timestamp epoch in
[the area table](opcode-area.csv) means matching high 32 bits of the
instruction timestamps. EXP and KECCAK256 count setup only. Arithmetic
rows include the handler's multiplication requests and exclude their workers.

The table gives **savings per successful instruction**. Visits use only
the opcode rows with method `mainnet_estimate` in [costs.csv](costs.csv).
Within each group the savings are identical on every successful path.

| Operations | Visits | Boolean bits saved | Witness words saved | Scratch accesses saved |
| --- | ---: | ---: | ---: | ---: |
| PUSH1–32 | 5,046,861 | 64 | 1 | 0 |
| ADD, SUB, comparisons, AND, OR, XOR, BYTE, SHL, SHR, SAR | 2,970,384 | 128 | 2 | 0 |
| ISZERO, NOT, CLZ | 570,342 | 209 | 8 | 1 |
| MUL, DIV, SDIV, MOD, SMOD, EXP, SIGNEXTEND | 233,319 | 273 | 9 | 1 |
| ADDMOD, MULMOD | 35,077 | 337 | 11 | 1 |
| MLOAD, CALLDATALOAD, SELFBALANCE | 583,543 | 64 | 1 | 0 |
| SLOAD, TLOAD, BLOCKHASH, BLOBHASH | 96,283 | 209 | 8 | 1 |
| KECCAK256 | 73,151 | 273 | 9 | 1 |
| BALANCE, EXTCODESIZE, EXTCODEHASH | 4,730 | 226 | 8 | 1 |

Across 9,613,690 visits the estimated savings are 976,435,872 Boolean
bits, 20,086,089 witness words and 1,012,902 scratch accesses. Each
eliminated scratch access removes one send and one receive.

Of the 289 paths in the 17 affected handlers, 254 use fewer Boolean bits,
253 use fewer rounded witness words and none increase either measure.
Lowering those paths together gives the following fixed costs. The maximum
nesting of sums increases by one in the shared description. When lowered
individually, the largest depth stays at six. Two individual fee failure
descriptions grow, by 494 bytes for account inspection and 1,218 for SLOAD.

| Metric | Before | After |
| --- | ---: | ---: |
| Boolean bits, one visit per path | 365,144 | 335,603 |
| Witness words, one visit per path | 9,743 | 9,131 |
| V-Spark bytes | 1,495,026 | 1,427,976 |
| Placements | 29,636 | 27,854 |
| Maximum nested sums | 9 | 10 |

### Remaining stack operands and storage owners

The next comparison starts at `a352529eee99e0937b48d6731157c07693188ec8`.
Each avoided tick saves 64 Boolean bits and one witness word. Storage
instructions and SELFBALANCE share the incoming step with the frame
owner read. Other instructions save one tick per operand. For LOG,
only paid events read their topics. The counts include the handler
alone and exclude workers, child execution and settlement.

| Operations | Nonfault visits | Ticks saved per visit | Witness words saved in sample |
| --- | ---: | ---: | ---: |
| JUMP | 1,017,999 | 1 | 1,017,999 |
| JUMPI | 974,765 | 2 | 1,949,530 |
| SLOAD, TLOAD, SELFBALANCE | 97,024 | 1 | 97,024 |
| SSTORE, TSTORE | 30,480 | 3 | 91,440 |
| CALL | 11,892 | 7 | 83,244 |
| STATICCALL, DELEGATECALL | 14,772 | 6 | 88,632 |
| CREATE, CREATE2 | 13 | 3, 4 | 50 |
| LOG0–4 | 11,617 | 2–6 | 55,216 |
| SELFDESTRUCT | 9 | 1 | 9 |

CALLCODE saves seven ticks. RETURN and REVERT each save two. They have
no separate nonfault counts in [costs.csv](costs.csv) and are excluded
from the estimate. The 2,158,571 counted visits save 216,521,216 Boolean
bits and 3,383,144 witness words. JUMP and JUMPI contribute 87.7% of both.

Of 276 paths, 181 use fewer Boolean bits and witness words. The other
95 are unchanged, including 65 copy and store controls. Tuple counts and
widths are unchanged throughout. Lowering the group together reduces
V-Spark from 4,264,294 to 4,090,774 bytes and placements from 91,938 to
87,334. Maximum nesting stays at 15. Lowered individually, the successful
CREATE path with large expansion grows by 336 bytes and CREATE2 with
small expansion by 1,002 bytes. All other individual descriptions are
the same size or smaller.

Across the three stack changes since `fe81d1f0e290540c986f74b2f8d5208215d3a12b`,
the 15-block projection saves **3,040,172,279 Boolean bits, 83,404,755
witness words and 7,005,937 scratch accesses**. The 18,971,103 nonfault
visits cover 117 opcode values. Each SLOAD, TLOAD and SELFBALANCE visit
counts once and includes both savings. Across the 1,491 registered paths,
434 use fewer Boolean bits and the rest are unchanged. Dividing the
estimated Boolean savings by the sample's 445,399,117 gas gives 6.83
fewer Boolean bits per gas. The [paired benchmark](opcode-results.md) reports the
combined runtime effect of all the changes.

### Combined stack layouts

Lowering all 501 paths of the 33 affected handlers together counts shared
definitions once. The table compares the same two revisions as
[stack-area.csv](stack-area.csv). The first two rows count one visit per
path. V-Spark estimates apply to this group alone.

| Metric | Before | After |
| --- | ---: | ---: |
| Boolean bits | 1,327,425 | 1,246,952 |
| Witness words | 33,517 | 32,094 |
| V-Spark bytes | 5,112,680 | 4,886,416 |
| Binary entries in bytes | 424,232 | 426,400 |
| Placements | 108,702 | 102,681 |
| Maximum nested sums | 15 | 15 |

When lowered separately, 430 descriptions shrink, 67 are unchanged and
four grow. The fee failure paths for account inspection and SLOAD grow by
494 and 636 bytes respectively. The CREATE and CREATE2 increases are the
ones noted above. The largest isolated path is still CREATE, increasing
from 373,440 to 373,776 bytes. The combined description shrinks by 4.43%.
