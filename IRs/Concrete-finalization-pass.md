# Program optimization snapshot

This snapshot records compiler commit
`9515ee3ea61619cbe1116f724e52070f347d6a35` and its complete Lean export.
The source JSON SHA-256 is
`b1e4ad4a4fcabfe2e32dfbff1244701a81350314cd45573ea0bf89c6abf96da4`.
The [physical catalogue](Concrete-components.csv) has 890 IDs: 855 Lean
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

SHA/RIPEMD shared kernels are under separate implementation review. MODEXP
admission, [full wide products](Concrete-wide-products.md) and modular
certification are staged pieces of the remaining native precompiles; they
are outside this 890-ID catalogue. The remaining fourteen precompile drivers
are not complete. [Native-product security](Concrete-bitz-soundness.md) and
active recursive/extracted verification retain their documented limitations.
Full-block integration and EVM refinement are also outside this snapshot.
