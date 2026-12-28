# MLOAD and MSTORE with separate memory growth paths

For the newer shared memory benchmark, see the [two-page summary](shared-expansion/public/zkEVM-Osaka.pdf), [detailed card](shared-expansion/public/zkEVM-Osaka-detailed.pdf) and [measurements](shared-expansion/README.md).

[Two-page benchmark](memory-access.pdf) · [Mainnet rates](throughput.csv) · [Per block](blocks.csv) · [Controlled workloads](controls.csv) · [Verifier](verifier.csv)

At 12 physical cores and 12 witness workers, sustained throughput changed from **4.670 to 4.697 MGas/s** (+0.59%). The split was faster on 12 of 15 blocks. [Paired runs](paired.csv) ranged from +0.50% to +0.66%. These measurements describe this sample on one machine. Fewer raw targets on a path do not guarantee a shorter proof time on every block.

## Mainnet throughput

All rates use whole-block gas. The 15 ZisK Osaka blocks contain 4,532 transactions and use 445,399,117 gas. For the sustained rate, divide the total gas by the sum of the block times. For the four distribution columns, first average the elapsed time per block on the split build, then compute one rate per block. The [input manifest](inputs.csv) includes parent and child hashes, input digests and proof digests.

| Cores | Workers | Baseline | Split | Change | Pair range | Mean | Median | Worst | Best | Trials¹ |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 2.106 | 2.113 | +0.36% | −0.10% to +0.85% | 2.108 | 2.071 | 1.695 | 2.646 | 8 |
| 12 | 12 | 4.670 | 4.697 | +0.59% | +0.50% to +0.66% | 4.635 | 4.559 | 3.626 | 5.943 | 8 |
| 24 | 24 | 6.205 | 6.238 | +0.54% | +0.01% to +1.12% | 6.105 | 5.985 | 4.579 | 8.013 | 8 |
| 24 | 12 | 6.267 | 6.300 | +0.53% | −0.04% to +1.08% | 6.155 | 6.049 | 4.638 | 8.118 | 8 |

¹ Timed trials per block per build. All rates are MGas/s. Pair range gives the lowest and highest throughput changes among the paired processes. The worker count limits witness generation. The prover can use all selected cores.

| Seconds at 12 cores per mainnet pass | Baseline | Split | Change |
| --- | ---: | ---: | ---: |
| Witness generation | 11.186 | 11.136 | −0.45% |
| Statement and packing | 2.095 | 2.112 | +0.83% |
| Prover | 82.102 | 81.579 | −0.64% |
| Witness + proof | 95.382 | 94.826 | −0.58% |

The Boolean R1CS portion of the prover took 13.291 s before and 12.641 s after (−4.89%) at 12 cores. [Throughput and stages](throughput.csv) gives the same breakdown for every configuration.

## Word accesses

The baseline already distinguished aligned from cross-word accesses. Both paths evaluated the full memory fee in [component-libraries/evm/src/opcodes/gas.rs:116-144](https://github.com/morgana-gpt/zoltraak/blob/73cec53d8fbb6575f253e4ffe329a262e53ba9d2/component-libraries/evm/src/opcodes/gas.rs#L116-L144). For a 32-byte access the required word count is ⌊(offset + 63) / 32⌋. The new check rules out nonzero high bits and an outgoing carry before narrowing to 21 bits. Only growth computes the two quadratic costs. MSTORE8 and variable ranges retain the general check.

All 1,004,497 successful word operations matched the [earlier mainnet path counts](../instruction-rom/opcode-gas/data/memory-groups.csv) by block, operation, alignment and growth. Of these, 773,188 stayed inside paid memory. Each such call saves 2,949 raw Boolean targets and 2,994 witness bits. A growing call saves 800 targets and 802 bits. The number of targets is fixed by the path, while pruning and elapsed time depend on the block.

The split also separates address overflow from insufficient expansion gas. For both opcodes, the out-of-range path saves 2,982 raw targets and insufficient gas saves 800. The earlier stack and base-gas checks have unchanged sizes. The 15 blocks contain no such faults, so these are static counts only. The signed boundary fixture in [examples/evm_block/tests/block.rs:86-161](https://github.com/morgana-gpt/zoltraak/blob/7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18/examples/evm_block/tests/block.rs#L86-L161) exercises exact and short gas, large offsets, overlapping writes and all 32 byte alignments.

| Opcode | All calls | Aligned, no growth | Share | All no growth | Share | Live cells Δ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| MLOAD | 443,265 | 405,773 | 91.54% | 442,129 | 99.74% | −63.85% |
| MSTORE | 561,232 | 292,956 | 52.20% | 331,059 | 58.99% | −42.40% |

The denominator for each share is all successful calls to that opcode. The last column covers all four paths together. The program totals below include all instructions, initialization and block processing.

| Metric | Word ops before | After | Change | Program before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Raw Boolean targets | 4,390,076,535 | 1,924,897,923 | −56.15% | 74,795,443,895 | 72,330,265,283 | −3.30% |
| Live Boolean cells | 3,996,846,071 | 1,922,126,851 | −51.91% | 70,424,138,354 | 68,349,419,134 | −2.95% |
| Live 64-bit groups × calls | 62,935,632 | 30,231,747 | −51.96% | 1,136,481,470 | 1,103,777,585 | −2.88% |
| Witness bits | 5,662,016,113 | 3,161,581,423 | −44.16% | 179,878,758,789 | 177,378,324,099 | −1.39% |
| Witness words | 88,913,865 | 49,736,513 | −44.06% | 2,847,794,249 | 2,808,616,897 | −1.38% |

Live cells decreased on all 15 blocks, by 1.09% to 4.00% of each whole program execution. An active 64-bit group contributes its target width for every call in that block. We exclude trailing padding, keep internal holes and count custom ports using the widths recorded by the key. See [work per block](cells.csv), [per-path totals](paths.csv) and [individual path counts](path-counts.csv).

## Matched workloads at 12 cores

A is the baseline and B is the split. Calls and live-cell changes come from the **mainnet sample**. Targets are raw Boolean targets per call. The rate columns come from **separate signed controls** at about 12 MGas each. Each pair uses byte-identical input files. All rates include transaction costs, setup and supporting instructions. We measured four timed proofs per build per control. The [controlled workloads](controls.csv) and [per-block data](blocks.csv) also give nanoseconds per gas separately for proving alone and for the full witness-to-proof interval. Both use the same whole-block gas denominator.

| Opcode | Alignment | Growth | Calls | Targets A | Targets B | Live cells Δ | MGas/s A | MGas/s B | Rate Δ |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| MLOAD | aligned | no | 405,773 | 4,221 | 1,272 | −66.79% | 2.244 | 2.677 | +19.29% |
| MLOAD | cross-word | no | 36,356 | 6,223 | 3,274 | −43.79% | 1.991 | 2.362 | +18.63% |
| MLOAD | aligned | yes | 87 | 4,221 | 3,421 | −15.64% | 3.153 | 3.251 | +3.09% |
| MLOAD | cross-word | yes | 1,049 | 6,223 | 5,423 | −12.30% | 2.597 | 2.637 | +1.55% |
| MSTORE | aligned | no | 292,956 | 3,844 | 895 | −74.08% | 2.432 | 3.403 | +39.95% |
| MSTORE | cross-word | no | 38,103 | 6,717 | 3,768 | −40.40% | 2.127 | 2.424 | +13.98% |
| MSTORE | aligned | yes | 168,452 | 3,844 | 3,044 | −12.18% | 3.202 | 3.265 | +1.98% |
| MSTORE | cross-word | yes | 61,721 | 6,717 | 5,917 | −6.58% | 2.551 | 2.586 | +1.38% |

The four fixed-alignment prepaid controls reserve two words at the start of each transaction. The growing controls each execute 497,516 target operations for 11,999,554 gas. Their aligned and cross-word versions reach exactly the same extent on each access. The initial access reaches two words and each subsequent access adds one. The baseline used one row layout per alignment, so the baseline per-path figures allocate each block's live rows uniformly over calls of that alignment.

| Mixed alignment | Gas | Target visits | Baseline MGas/s | Split MGas/s | Change |
| --- | ---: | ---: | ---: | ---: | ---: |
| MLOAD, prepaid | 11,997,360 | 1,182,660 | 2.180 | 2.578 | +18.22% |
| MSTORE, prepaid | 11,999,040 | 1,051,440 | 2.356 | 3.273 | +38.94% |
| MSTORE, mixed growth | 11,990,720 | 609,360 | 2.346 | 2.508 | +6.91% |

The first two mixed controls use observed alignment frequencies with a prepaid range. The third approximates the observed frequency of store growth and alignment conditional on growth. Counts of target operations in the input manifest exclude the single MSTORE that prepays two words per transaction in these three blocks and the four fixed-alignment prepaid cases. Direct comparisons are within each row. [Trial data](proof-trials.csv) includes the warm-ups and inclusive and exclusive phase times.

The aligned prepaid MSTORE block saved 1,408 ms in total. The savings included 381 ms in Boolean R1CS, 443 ms in commitment and 384 ms in opening. For the prepaid cross-word MSTORE block, the corresponding savings were 338, 92 and 71 ms. These differences explain why similar Boolean savings can result in different whole-block rates.

On the split build, a separate check confirmed that one and 12 witness workers produced identical counts, layouts and image words on all 26 inputs (109.91 GiB of images compared). This check includes both sides of the permutation. The [input manifest](inputs.csv) records the size of each set of images.

## Verifier costs

| Per mainnet block | Baseline | Split | Change |
| --- | ---: | ---: | ---: |
| Verification on 1 core (ms) | 196.04 | 196.04 | <0.01% |
| Verification on 12 cores (ms) | 173.16 | 173.59 | +0.25% |
| Mean proof size (bytes) | 405,615 | 405,139 | −0.12% |

Verification uses a resident key and a pre-decoded proof. Each process builds one key. The 12-core pairs moved in opposite directions, so the small difference in their pooled means is inconclusive. The component count increased from 1,088 to 1,094. Linear support rows stayed at 264,938. Nonzeros increased 0.076%, point products 0.278% and fresh products 0.225%. The V-SPARK description grew by 44 KiB with depth unchanged at 18. The PDF shows mean proof size, median time to build one key and maximum process RSS over the 12-core mainnet proving runs. [Linear layer](linear-layer.csv) contains the static sizes and [verifier trials](verifier-trials.csv) lists individual timings.

## Measurement conditions

- AMD EPYC 7443P, physical cores pinned from CPU 0, one hardware thread per core. Rust nightly 2026-12-09, native CPU, optimized WG1 and WG2. The [process log](runs.csv) records core counts, witness workers, executable hashes, memory, CPU accounting and key build time. The job monitor recorded no overlap with other proof, witness or compiler jobs.
- The baseline uses the compact ROM binary built at `749713c174fa7d2a9dbdafc85291186dc567b73c`. Only documentation and separate benchmark examples changed between that revision and the parent `73cec53d8fbb6575f253e4ffe329a262e53ba9d2`. The split at `d6725b6f26c33bed5e85a426f5e5a23739a803d2` includes the implementation in `7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18` and benchmark tooling. The build settings match for both witness stages and the proof, witness and verification executables.
- Each timed proof includes fresh witness generation, the public statement, packing and proving. Reading and decoding files, building the key, verification and serialization are outside that timer. Every proof was verified against both public header hashes.
- Each comparison starts a fresh process per build, one key per process. Each process warms up every input once before its timed trials. The first pair runs baseline then split in forward order. The second reverses both build order and block order. The third and fourth mainnet pairs keep the same respective block orders and swap which build goes first. The [pass log](passes.csv) records each completed proving process. Runs used two timed passes per process. One 24-core baseline process with 12 witness workers stopped during warm-up. We restarted it from the beginning and used only the complete replacement.
- 1,048 timed proofs and 524 warm-ups passed. Repeated proofs matched byte for byte within each build. There were 1,080 additional standalone verifications, including warm-ups. At each core count, each build had 16 timed checks per mainnet proof. Each build uses its own key.
- Keccak includes its paired prefix and the exclusive packed base. BitZ is the inner integer reduction. Boolean includes preparation, projection, rounds and normalization. Grand product includes preparation and rounds. Field includes setup and rounds. The remaining prover time contains commitment, tiling, openings and other work. WG1 and WG2 can overlap.

## Reproduction

Use a separate checkout and target directory for each revision. Run the following from each repository root. The baseline at `749713c174fa7d2a9dbdafc85291186dc567b73c` contains the three timing examples. The extra workload generator and memory counter belong to the split revision.

```bash
ulimit -s 131072
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS='-C target-cpu=native'
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$PWD/target" RAYON_NUM_THREADS=12
export CARGO_BUILD_JOBS=4
export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
cargo xtask codegen evm_block
examples=(--example prove_cost --example verify_cost --example witness_cost)
if test -f examples/evm_block/examples/opcode_cases.rs
then
  examples+=(--example opcode_cases --example memory_fees)
fi
cargo build --release --locked --features timings --manifest-path examples/evm_block/Cargo.toml \
  --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=256' \
  --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=256' \
  "${examples[@]}"
```

Generate both sets of controls once in the split checkout. Reuse the files as-is on the baseline. The input manifest lists the selected names and expected gas. The following invocations illustrate a 12-core process with one input. Append groups of the same arguments in the recorded order for a full run. The capture directory must be new.

```bash
bin="$CARGO_TARGET_DIR/release/examples"
"$bin/opcode_cases" ordinary
"$bin/opcode_cases" growing --memory-growth
read -r name parent child marker < <(awk '$1 == "mload-grow-cross" {print}' growing/cases)
block_rlp="growing/$name.rlp"
witness_json="growing/$name.json"
EVM_BLOCK_CAPTURE_DIR=capture taskset -c 0-11 "$bin/prove_cost" 2 fresh --witness-workers 12 \
  "$parent" "$child" "$block_rlp" "$witness_json" -
taskset -c 0-11 "$bin/memory_fees" --all capture/stats.json 12 "$block_rlp" "$witness_json"
taskset -c 0-11 "$bin/witness_cost" --check 1 "$block_rlp" "$witness_json"
taskset -c 0-11 "$bin/verify_cost" 8 "$parent" "$child" capture/proofs/0.json
```

For the baseline, run its proof, worker and verifier executables with the same absolute paths to the input files. Use separate capture directories and the matching proof for each build. To reproduce the baseline memory counts, compile the memory counter in [examples/evm_block/examples/memory_fees.rs:73-112](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/memory_fees.rs#L73-L112) from the split revision against the baseline libraries in a separate diagnostic build. Pass the baseline key statistics to that counter.

| Purpose | Published source |
| --- | --- |
| Range check and growth decision | [component-libraries/evm/src/bytes.rs:122-156](https://github.com/morgana-gpt/zoltraak/blob/7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18/component-libraries/evm/src/bytes.rs#L122-L156) |
| Full-width gas debit | [component-libraries/evm/src/opcodes/gas.rs:144-158](https://github.com/morgana-gpt/zoltraak/blob/7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18/component-libraries/evm/src/opcodes/gas.rs#L144-L158) |
| Boundary and byte order tests | [examples/evm_block/tests/block.rs:86-161](https://github.com/morgana-gpt/zoltraak/blob/7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18/examples/evm_block/tests/block.rs#L86-L161) |
| Serial and parallel proofs | [examples/evm_block/tests/block.rs:766-801](https://github.com/morgana-gpt/zoltraak/blob/7d2f5fd31eafedbe808d0b6cc57b1851f65e9d18/examples/evm_block/tests/block.rs#L766-L801) |
| Serial and parallel witness images | [examples/evm_block/examples/witness_cost.rs:28-58](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/witness_cost.rs#L28-L58) |
| Matched growing workloads | [examples/evm_block/examples/opcode_cases.rs:418-455](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/opcode_cases.rs#L418-L455) |
| Trace-weighted stores | [examples/evm_block/examples/opcode_cases.rs:378-416](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/opcode_cases.rs#L378-L416) |
| Component widths | [examples/evm_block/examples/memory_fees.rs:73-112](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/memory_fees.rs#L73-L112) |
| Live group count | [examples/evm_block/examples/memory_fees.rs:124-142](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/memory_fees.rs#L124-L142) |
| Witness and proof interval | [examples/evm_block/src/lib.rs:274-330](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/src/lib.rs#L274-L330) |
| Proof comparison | [examples/evm_block/examples/prove_cost.rs:149-180](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/prove_cost.rs#L149-L180) |
| Standalone verification | [examples/evm_block/examples/verify_cost.rs:61-73](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/examples/evm_block/examples/verify_cost.rs#L61-L73) |
