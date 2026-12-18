# Code loading and JUMPDEST precomputation

This is the direct Word DSL migration of code loading. It prepares immutable code and its JUMPDEST bitmap before execution. A JUMP or taken JUMPI checks that precomputed bitmap; it never rescans code at runtime. The [packed scanner fragment](https://github.com/morgana-gpt/zoltraak/blob/3193dbf10c8092ab1e42f031f90f7004f00d7ac8/ZoltraakEVM/ZkEvm/WordDsl/CodeScanner.lean#L19-L143), [eleven allocation/scan bodies](https://github.com/morgana-gpt/zoltraak/blob/faf26791cdab8caf0ad9807c41dd023ef0eb72f1/ZoltraakEVM/ZkEvm/WordDsl/CodeLoading.lean#L23-L176), and [three finalization/hash-adapter bodies](https://github.com/morgana-gpt/zoltraak/blob/faf26791cdab8caf0ad9807c41dd023ef0eb72f1/ZoltraakEVM/ZkEvm/WordDsl/CodeFinalization.lean#L49-L128) are published. Complete linked proofs cover direct loading into an actual JUMP and a real scan-only RAM snapshot. Cryptographic authentication and the remaining boundary obligations are listed explicitly below.

## Code objects and commands

A **code object** has a globally fresh owner identifier, a semantic byte length N, an execution-ROM view in namespace 5, a JUMPDEST bitmap in namespace 1, and a delegation property in namespace 7 at key zero. A hashed object also has a code-hash manifest in namespace 7 at key N. N is nonzero for a fresh object, so those two property keys are distinct. Owner zero denotes empty code and has a separate once-only authorization.

The loader supports these commands. A ticket identifies a client's particular load request; it is distinct from a code owner. The [shared constructors](https://github.com/morgana-gpt/zoltraak/blob/faf26791cdab8caf0ad9807c41dd023ef0eb72f1/ZoltraakEVM/ZkEvm/WordDsl/CodeLoadingProtocol.lean#L12-L42) define their exact public tuples.

| Command | Mode | Action |
| --- | ---: | --- |
| Load direct code | 0 | Allocate a fresh owner, declare private byte preimages, build their bitmap, and request hashing of the original N bytes. The caller must bind the returned hash to its authenticated expected hash. |
| Load a hashed RAM snapshot | 1 | Copy the selected RAM byte range into a fresh owner, scan the copied bytes, and request their hash. |
| Authorize empty code | 2 | Declare only the zero delegation property of owner zero. This is a once-only root authorization, with execution identifier and client ticket both zero. |
| Load a scan-only RAM snapshot | 3 | Perform the same fresh copy and scan, then return the code object without claiming a digest. This path supports initcode/catalogue use. |

The empty versions of modes 0, 1 and 3 return owner zero without allocating an owner or declaring ROM/bitmap cells. Hashed empty replies use the fixed empty-code digest.

Snapshot requests retain the existing size bound N ≤ 49,152, a 26-bit source address and source address + N < 2²⁶. The fresh target owner differs from the source owner. Direct requests retain a full 64-bit N; the loader must not silently truncate it to an EVM deployed-code size assumption.

## Owned resource tuples

Every field below is one word. Memory values contain four little-endian word limbs. These channels retain the existing public loader/copy/hash interface.

| Purpose | Tuple |
| --- | --- |
| Load request | `[36, run, client_ticket, clock, size, mode, source_owner, source_address]` |
| Global owner frontier | `[27, next_owner]` |
| Scan cursor | `[37, run, client_ticket, clock, handle, size, index, remaining, skip, mode]` |
| Pending snapshot copy | `[39, run, client_ticket, handle, size, copy_ticket, mode]` |
| Copy completion | `[6, run, copy_ticket, completed_clock]` |
| Pending hash | `[38, run, client_ticket, handle, size, hash_ticket]` |
| Hash request | `[32, run, hash_ticket, start_clock, 5, handle, 0, size]` |
| Hash completion | `[34, run, hash_ticket, completed_clock, digest_0, digest_1, digest_2, digest_3, 5, handle]` |
| Hashed reply | `[40, run, client_ticket, clock, handle, size, digest_0, digest_1, digest_2, digest_3]` |
| Scan-only reply | `[44, run, client_ticket, clock, handle, size]` |

Allocation consumes an owned positive, nonmaximal owner-frontier endpoint and emits its checked successor. A combined block must authorize one canonical nonrollback stream or explicitly disjoint ranges across its code, frame, creation and settlement allocations; a new run label alone cannot reset freshness. A generic RAM demand does not by itself establish fresh ownership, and the loader fragment does not prove block-wide admission/coverage of allocator sources.

A snapshot uses the shared copy cursor in channel 17, with source namespace 0, destination owner equal to the fresh code owner, destination address zero, and valid byte count equal to N. The loader resumes only through the corresponding channel-6 completion and checks copy_ticket < completed_clock. Channels 109/110 and admitted namespace-2 facts belong to the separate immutable-input provider; this loader does not create such facts.

## Packed scanner

The scanner processes one 32-byte word per visit. Its state `skip` is the number of remaining PUSH-data bytes, in 0..32. For each live byte:

1. If skip is positive, decrement it and do not mark an instruction.
2. Otherwise, mark the byte exactly when it equals JUMPDEST (0x5B).
3. If that instruction byte is PUSH1 through PUSH32, replace skip with its immediate width.

Inactive padding bytes leave skip unchanged. A truncated final PUSH can therefore finish with a positive skip. Bitmap bit i always describes code byte i, where code bytes are read in EVM big-endian order.

Four checked advice words pack the countdown before each byte into six low bits of each byte lane. The source checks their unused bits, the initial countdown, all 32 transitions and the carried final countdown. They are a compact representation of a uniquely determined execution trace, rather than an unchecked host predicate. The [pure advice producer](https://github.com/morgana-gpt/zoltraak/blob/3193dbf10c8092ab1e42f031f90f7004f00d7ac8/ZoltraakEVM/ZkEvm/WordDsl/CodeScanner.lean#L145-L160) is separate from these validity constraints.

Packed word additions implement the bytewise zero tests, decrements and PUSH widths. The source's range constraints ensure these operations have no unintended interbyte carries or borrows. Instruction, PUSH and JUMPDEST flags occupy only the high bit of each byte lane. Constant field coefficients then gather eight flags at a time; fixed AND/extraction checks justify the needed projections.

For a sparse word x whose possible bits are 0, 8, …, 56, the reversed-byte gather is the high byte of `0x8040201008040201 · x XOR 0x0d · (x AND 2⁵⁶)`, with products in the pinned F64. Its output bit 7−i is input bit 8i. The correction removes the sole field-reduction spill into that high byte. This identity is used only after flag sparsity is constrained. Coefficients live in the affine matrix and do not create FieldMul chiplet calls.

The full-word and partial-word fragments share the same construction. A partial word has a checked live count in 1..31 and canonical literal zero padding. This permits the scanner to share its physical code words directly with the execution-ROM declaration. A fresh RAM snapshot has zero in those untouched bytes; a direct private preimage can choose zero padding without changing the hash of its first N bytes.

The actual compiler geometries are:

| Fragment | Primary words | Add calls | AND calls | FieldMul calls | Mask calls | Arithmetic image words |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Complete 32-byte block | 86 | 21 | 61 | 4 | 0 | 300 |
| Partial 1..31-byte block | 106 | 22 | 79 | 10 | 1 | 379 |

These count the standalone fragment, including its four trace advice words, and exclude loader cursor/history bookkeeping. The full block has nine input words; the partial block has ten. The remaining primary words are deterministic instruction results; there are no separate per-byte scalar counters. Constant field products remain affine port expressions. No performance result is inferred from these counts.

## Padding, properties and hash boundaries

For N = 32q + r, the execution-ROM view occupies q + 2 whole words. A scanner declares the original ceil(N/32) words with zero padding in its last word. Finalization always declares a new zero word at q + 1 and declares word q exactly when r is zero. The inactive q pair otherwise cancels identically. Deriving q from N >> 5 avoids overflowing an N + 32 computation; q + 1 can require 60 bits.

Finalization reads the first execution-ROM word once to compute the delegation property. Exactly when N = 23 and the first three bytes are EF 01 00, it records the following 20-byte target and a set designation bit; otherwise the property is zero. Moving this job-level work out of the scanner eliminates distinct first-word/rest-word scanner bodies. Finalization advances the clock before issuing the hash or scan-only reply.

Hashing requests exactly the original N bytes in namespace 5, rather than the padded view. A hashed completion binds both that namespace and the code owner, checks a later completion clock, declares the manifest and returns the digest to the requesting client. Private bytes are not authenticated merely by being declared. A real Keccak receipt/backend and the caller's authenticated expected-hash comparison remain explicit obligations before claiming authenticated code loading or complete EVM execution.

## Validation status

The [retained executable checkpoint](https://github.com/morgana-gpt/zoltraak/blob/3193dbf10c8092ab1e42f031f90f7004f00d7ac8/benchmarks/word-chiplets/code-scanner-validation.json#L1-L39) covers 9,503 independent byte/countdown cases, rejection of all 512 single-bit perturbations of packed trace advice, and 41 invalid countdown/count/padding guards. One actual aggregate WHIR proof accepts 65 full and 65 partial visits; two fresh altered-bitmap proofs reject. Lean compilation and schema export also pass.

The [loader integration checkpoint](https://github.com/morgana-gpt/zoltraak/blob/faf26791cdab8caf0ad9807c41dd023ef0eb72f1/benchmarks/word-chiplets/code-loading-validation.json#L1-L150) adds three complete direct-load proofs for 23, 32 and 70 bytes. Each connects global owner allocation, real scanner cursors, ROM/bitmap/property/tail declarations, the hash-completion adapter and an actual JUMP whose bitmap comes from that scan. These include a 23-byte delegation designation, PUSH data spanning two words and truncated final PUSH instructions. Their hash request/completion exchange remains an explicit public accelerator boundary; it is not a proof of Keccak or authenticated account-code equality.

A fourth proof copies seven actual bytes from RAM offset five into a fresh RAM owner, using four existing copy-engine bodies. Its real whole-copy completion joins the pending loader continuation, then the partial scanner and scan-only finalizer. All internal copy/loader cursor and completion tuples close. The public boundary supplies independent initial/final source RAM and fresh-zero target RAM facts and receives the actual scratch declaration demand; that declaration provider and source authentication are still outside this checkpoint. A consistently forged copied ROM, wrong copy ticket, locally valid forged JUMP bitmap, wrong hash namespace and wrong pending code owner all reject.

The complete loader source geometry is:

| Bodies | Count | Primary words per body | Arithmetic image words per body |
| --- | ---: | ---: | ---: |
| Empty-property authorization | 1 | 1 | 0 |
| Hashed empty reply / scan-only empty reply | 2 | 6 / 5 | 3 / 0 |
| Nonempty direct start | 1 | 8 | 15 |
| Hashed / scan-only snapshot starts | 2 | 17 | 53 |
| After actual snapshot copy | 1 | 8 | 5 |
| Full / partial direct scan | 2 | 98 / 116 | 318 / 392 |
| Full / partial snapshot scan | 2 | 101 / 119 | 323 / 397 |
| Hashed / scan-only finalization | 2 | 36 / 35 | 72 / 69 |
| Hash completion and manifest declaration | 1 | 12 | 5 |

Arithmetic image counts exclude the resource-permutation images added by global linking. No per-byte read/write service component or separate first-word scanner is introduced. The sources with zero arithmetic images still have their exact resource tuples in the linked protocol.

Global frontier/root authorization, the actual Keccak backend, authenticated expected-hash binding, and the remaining RAM/input declaration boundaries must be connected before claiming authenticated code loading or complete EVM execution. The empty authorization/reply bodies compile but have no separate connected fixture in this checkpoint. Retained scanner and loader drivers, fixtures and reports are respectively in `/home/codex/work/evm-message-proof-artifacts/word-chiplets/code-scanner-v1` and `/home/codex/work/evm-message-proof-artifacts/word-chiplets/code-loading-v1`. Generated build/proof artifacts are not committed to the source tree. Formal Lean equivalence proofs are outside this implementation pass.
