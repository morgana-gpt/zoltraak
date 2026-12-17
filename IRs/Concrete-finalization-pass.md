# Program optimization snapshots

This snapshot records compiler commit
`9515ee3ea61619cbe1116f724e52070f347d6a35` and its complete Lean export.
The source JSON SHA-256 is
`b1e4ad4a4fcabfe2e32dfbff1244701a81350314cd45573ea0bf89c6abf96da4`.
The [890-ID physical catalogue](https://github.com/morgana-gpt/zoltraak/blob/896f305c1633e459a9c174470b9fb3fb47a2d6a2/IRs/Concrete-components.csv) has 890 IDs: 855 Lean
definitions and 35 Rust/backend definitions. The review excludes 69 uncalled
standalone helpers and expands shared opcode names into separate display rows.

## Program area

The earlier comparison point is the published packed-control catalogue at
`d491749e5af3b465ca9fcc05d7af62d23debf8bb`. Both columns count each physical
definition once. Native relation costs are additional to Boolean rows.

| Static quantity | Earlier catalogue | This snapshot |
| --- | ---: | ---: |
| Full catalogue IDs | 922 | 890 |
| Review IDs | 853 | 821 |
| Review display rows | 1,093 | 1,061 |
| Review witness words | 44,411 | 42,141 |
| Review Boolean rows | 1,020,579 | 931,661 |
| Review Boolean terms | 6,251,567 | 5,412,872 |
| Full Boolean rows | 1,057,679 | 968,127 |
| Full Boolean terms | 6,531,230 | 5,686,234 |

Review terms decrease by 13.4%; review rows decrease by 8.7%. These are static
library sums. Executing a component many times charges its work many times.

## Implemented constructions

- [Hot control](Concrete-hot-control.md) uses nine tuple words. Gas, stack
  height and paid memory extent occupy one 32 + 11 + 21-bit word. Handles,
  clocks, PC and original code size retain justified 64-bit carriers.
- [Copy cursors](Concrete-copy.md) use eight words, with bounded counters,
  namespace, alignment and direction packed into one carrier. Shared funnels
  and rotations reduce variable-offset copying and MLOAD/MSTORE bodies.
- [Execution padding](Concrete-execution-padding.md) supplies real zero bytes
  through original size + 32. Sequential fetch and PUSH use authenticated
  reads; taken jumps retain original-size and JUMPDEST validation.
- [Scratch declarations](Concrete-declarations.md) share four IDs across RAM,
  stack, cold frame fields and log metadata: one anchor and 16/8/1-key batches.
  Sorted keys, complete ownership, limits and actual final timestamps remain
  constrained. Short tails can increase visits and port words.
- Memory expansion uses an exact 21-by-22-bit product and the nine-bit square
  remainder. It subtracts the complete charge from remaining gas immediately.
  The current general/one-word/exceptional helpers use 1,967/270/2,292 rows.
- [Native integer products](Concrete-mul256-native.md) constrain
  ab = c + 2²⁵⁶d with sixteen committed u64 limbs. All full/low width wrappers,
  division, modular arithmetic and EXP use that shared implementation.
- The Boolean compiler folds x·x = x, 0·x = 0 and 1·x = x after affine
  normalization. This also recognizes equal operands and constants hidden by
  different XOR expressions. It changes no component ID or port protocol.

The gas profile remains initial frame gas < 2³². Width reductions use that
profile or explicit structural bounds; it does not bound arbitrary clock or
allocator offsets.

## Complete admitted-message executions

Both regenerated witnesses close every private/resource message against the
same independently retained public claims as the earlier nested executions.
They include code preparation, nested CALL, storage authentication, output and
gas/root binding. The comparison below starts from the packed-control baseline
used in [the population report](Concrete-load-balance.md), so it does not count
the earlier eleven-to-nine-word control change again.

| Dynamic source quantity | Success before → after | Revert before → after |
| --- | ---: | ---: |
| Visits | 428 → 445 | 277 → 294 |
| Active IDs | 116 → 108 | 116 → 108 |
| Witness words | 15,084 → 15,044 | 9,764 → 9,722 |
| Boolean rows | 302,968 → 293,541 | 220,754 → 211,219 |
| Boolean terms | 1,889,756 → 1,813,697 | 1,423,919 → 1,347,472 |
| Unpadded port words | 31,438 → 31,748 | 20,156 → 20,466 |
| Native Keccak permutations | 17 → 17 | 11 → 11 |
| Native integer products | 0 → 0 | 0 → 0 |

Shared declarations concentrate visits on fewer IDs but add seventeen visits
and 310 port words in each case. Dynamic row savings are about 3.1%/4.3%,
smaller than static library savings. These selected messages do not exercise
the replaced integer arithmetic or every copy alignment.

## Actual backend proofs

One cold proof was generated for each optimized witness with the integrated
[matrix-graph backend](Concrete-vspark-integration.md). Both verify against
the unchanged independent typed claims; four retained changed-root/output
claims reject. Proving uses the actual complete library and native Keccak.

| Quantity | Nested success | Nested revert |
| --- | ---: | ---: |
| Source IDs / complete proof IDs | 890 / 903 | 890 / 903 |
| Live committed words | 15,770 | 10,270 |
| Header tiles | 409 | 379 |
| Source compile | 5.007 s | 4.980 s |
| Validation, key setup and packing | 19.838 s | 20.240 s |
| Cold prove | 21.908 s | 22.025 s |
| Verify | 0.227 s | 0.228 s |
| Proof bytes | 115,937 | 105,049 |
| Peak resident memory | 2,748,348 KiB | 2,742,576 KiB |

Parameters remain protocol fourteen, ordinary Boolean profile, inverse-rate
log one, 24 backend threads and 48 Rayon threads, with generic x86_64 release
settings. Header word bits are fourteen; the PCS stack log is sixteen. Written
1,024-word lanes remain sixteen/eleven. The source/output/tuple/component axes
remain sixteen/fifteen/six/ten. Witness generation and source compilation are
outside the prove timer. Cold graph expansion is inside it.

These are individual measured runs. Static savings alone do not establish a
proportional runtime improvement. SHA-256 and RIPEMD-160 still set the global
source/row dimensions despite having no visits here, so their decomposition
is the next program target.

## Reproduction and remaining scope

The maintained [recipe executor](Concrete-message-replay.md) regenerates frames
from explicit component choices and advice. The versioned
[nested-message recipes](../benchmarks/evm/README.md) reproduce these claims
and executions. They are admitted-message recipes; general bytecode witness
scheduling and signed transaction admission are separate integration work.

The later shared-kernel snapshot is recorded below. MODEXP
admission, [full wide products](Concrete-wide-products.md) and modular
certification are staged pieces of the remaining native precompiles; they
are outside this 890-ID catalogue. The remaining fourteen precompile drivers
are not complete. [Native-product security](Concrete-bitz-soundness.md) and
active recursive/extracted verification retain their documented limitations.
Full-block integration and EVM refinement are also outside this snapshot.


## Shared hash-kernel snapshot

Compiler `896f305c1633e459a9c174470b9fb3fb47a2d6a2` replaces the large SHA
compression body with shared schedule/round kernels and divides RIPEMD into
five fixed dual-line phases. [SHA details](Concrete-sha256-compression.md) and
[RIPEMD details](Concrete-ripemd160-compression.md) define their exact call
receipts, constants, bit widths and static/dynamic tradeoffs.

The [current physical catalogue](Concrete-components.csv) has 897 IDs
(855 Lean and 42 Rust/backend), of which 828 are in the review scope.
It totals 945,343 Boolean rows and 5,454,371 terms; review totals are
908,877 rows and 5,181,009 terms. This adds seven IDs and removes 22,784 rows
and 231,863 terms relative to the first snapshot. Existing IDs and the public
compression interfaces remain unchanged.

Maximum source and output dimensions decrease from 16/15 bits to 14/14.
The largest frame is now the creation transfer body at 246 words; the largest
row span is SELFDESTRUCT at 8,616. Tuple width remains 52 words in the source
and 56 after public proof transport. Neither hash family is visited by the
retained nested messages, so their dynamic source work and packed layouts
remain exactly those in the earlier table.

| Cold proof measurement | Nested success | Nested revert |
| --- | ---: | ---: |
| Source compile | 4.955 s | 4.931 s |
| Validation, key setup and packing | 18.668 s | 18.796 s |
| Prove | 21.155 s | 21.104 s |
| Verify | 0.212 s | 0.204 s |
| Proof bytes | 114,529 | 106,609 |
| Peak resident memory | 2,732,444 KiB | 2,728,224 KiB |

Both proofs verify with the unchanged public claims and the same build,
profile and thread settings. These are one run each. Universal contraction
still takes about 9.62 seconds and cold scatter/maps about 7.48 seconds.
The reduced dimensions give a modest change in these measurements; they do
not imply a proportional proving speedup. The subsequent focused prover pass
addresses redundant inactive work and cold support reconstruction.

## Gas and workload of the fourteen-second baseline

The earlier approximately 14.3-second warm-prover measurement used the
nested-success recipe: 1,000,000 execution gas supplied, 985,251 returned,
14,749 consumed and zero refund. Signed-transaction admission and intrinsic
transaction gas are outside this admitted-message interface.

It executes 25 EVM opcode steps: eighteen PUSHes, one CALL, one SSTORE,
two MSTORE8s, one LOG and two RETURNs. The full baseline has 428 source
component visits and seventeen Keccak permutations, including state/code
and public output authentication. Trie decoding/authentication and PUSH
handling dominate the Boolean work. There is no heavy arithmetic or native
precompile workload. The approximately 14.3 seconds excludes witness generation,
source compilation and key setup; it is a warm proving measurement rather
than a representative gas-throughput measurement.

## Subsequent inactive-component fix

The [folding identity and measurements](Prover-inactive-components.md) remove
zero-visit source work while reconstructing every needed matrix value before
component interpolation. The success/revert contraction times fall from about
9.62 seconds to 1.42/1.37 seconds; cold proving falls to 12.95/12.86 seconds.
Both proofs, keys, statements, headers and metadata remain byte-identical.
Cold sparse-support reconstruction still costs about 7.45 seconds and is
the next targeted prover fix. Program component definitions are unchanged.
