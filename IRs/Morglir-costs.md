# Morglir component costs by opcode

See the [static component ID distribution](Morglir-distribution.md) for opcode variants and shared helper counts.

**An ordinary ADD uses one component visit and four scalar RAM ticks. A successful SSTORE uses three visits and twenty ticks. Copying 1 KiB with MCOPY uses 98 visits.** These are counts for the supplied Morglir construction. The [three IRs](Core.md#deterministic-ir) permit different implementations.

## Counting convention

A visit is one node of the constructed component call tree. I set every component tariff to one in Morglir's price formulas. A scalar RAM tick is one timed scalar access. A permutation kernel can consume one visit and zero RAM ticks. These counts do not measure gas, gate count, proving time or the number of distinct component definitions. Costs below exclude subsequent opcodes. Count a child execution once, even when it reverts.

The [review](Morglir.md#scope-of-the-review) identifies the archive. No published Morglir commit was available to verify. Source references below are module names within that archive, mainly under Morglir.Completeness. I derived the counts from the definitions. I did not run a block trace or rebuild the entire pricing proof.

## Fixed costs

These are successful paths unless a different outcome is indicated. Each row includes the opcode visit.

| Opcode or path | Visits | Scalar RAM ticks |
|---|---:|---:|
| POP, JUMPDEST | 1 | 1 |
| PUSH0–PUSH32, GAS, MSIZE | 1 | 2 |
| DUP1–16, unary word operations | 1 | 3 |
| Binary word operations including ADD, MUL, DIV, EXP, shifts | 1 | 4 |
| SWAP1–16, ADDMOD, MULMOD | 1 | 5 |
| PC, environment and buffer size reads | 1 | 3 |
| JUMP, taken JUMPI, untaken JUMPI | 1 | 4, 5, 3 respectively |
| MLOAD aligned / unaligned | 1 | 4 / 5 |
| MSTORE aligned / unaligned | 1 | 4 / 7 |
| MSTORE8 | 1 | 5 |
| BLOCKHASH / BLOBHASH, live lookup | 1 | 6 / 5 |
| BLOCKHASH / BLOBHASH, zero path | 1 | 4 |
| CALLDATALOAD | 2 | 4 + 0–2 source reads |
| SELFBALANCE | 1 | 4 |
| BALANCE warm / cold | 1 / 2 | 5 / 12 |
| EXTCODESIZE, EXTCODEHASH warm / cold | 1 / 2 | 6 / 13 |
| SLOAD warm / cold | 1 / 2 | 5 / 12 |
| SSTORE warm or cold | 3 | 20 |
| TLOAD / TSTORE | 1 / 2 | 5 / 12 |
| STOP, INVALID, undefined byte | 1 | 3 |
| RETURN, REVERT before caller settlement | 1 | 5 |

The 95 pure opcode bytes each have a single success visit. Their ticks are one decoded fetch plus stack reads and writes. POP only changes the stack pointer. For MSTORE, an aligned word needs one write, while an unaligned word needs two reads and two writes. Cold SLOAD adds a journal record for warmth. The native constructor selects the ordinary SSTORE body with two record visits even for a no-op value. The directory also registers a zero-refund-delta specialization. A warm SLOAD followed by SSTORE therefore takes **4 visits and 25 ticks** before stack preparation or rollback.

Sources include NativeWorldDispatch 140–168, 210–220 and 243–253, NativeOpcodeDispatch 106–112, OpcodeTrace, MemoryOpcode, AccountReadKind, NativeLoadBorrowed, ExitTrace and Zoltraak.Stack 302–330.

## Variable costs

Let n be the number of bytes, q(n) = ⌈n / 32⌉, b(n) = ⌊n / 136⌋ + 1, and c = 1 for a cold account and 0 otherwise. The padded Keccak tail counts even at an exact multiple of 136.

| Opcode | Visits | Components charged |
|---|---:|---|
| CALLDATACOPY, CODECOPY, RETURNDATACOPY | 2 + 3q(n) | Opcode, done, then one step, source and store per chunk |
| MCOPY | 1 if empty, otherwise 2 + 3q(n) | Empty shortcut or the same three visits per chunk |
| EXTCODECOPY | 3 + c + 3q(n) | Copy plus account prefix and optional warmth record |
| KECCAK256 | 1 if empty, otherwise 2 + 2b(n) | Opcode, hash entry, one block visit and one permutation per padded block |
| LOG0–LOG4 retained | 3 + q(n) | Opcode, record and comparison costing 1 + q(n) |
| LOG0–LOG4 discarded | 1 | No receipt comparison or journal record |

| Bytes | Buffer copy | MCOPY | KECCAK256 | Retained LOG |
|---:|---:|---:|---:|---:|
| 0 | 2 | 1 | 1 | 3 |
| 32 | 5 | 5 | 4 | 4 |
| 33 | 8 | 8 | 4 | 5 |
| 135 | 17 | 17 | 4 | 8 |
| 136 | 17 | 17 | 6 | 8 |
| 1,024 | 98 | 98 | 18 | 35 |

Alignment affects the scalar work. MCOPY starts at 4 ticks, buffer copy at 5 and EXTCODECOPY at 8 + 7c. Each chunk adds its actual source reads and destination accesses. A full aligned in-bounds chunk takes one read and one write. A chunk crossing both word boundaries can take two source reads and four destination accesses. Thus an aligned 1 KiB MCOPY costs 68 ticks. KECCAK256 starts at 4 ticks and reads 5 or 6 words per full block plus the words intersecting a nonempty tail.

Sources include SourceCopyPlan 108–120, MemoryCopyPlan 56–63, NativeMCopyCost 16–21, NativeExtcopyRun 42–48, NativeStepKeccak 22–27, DirectHashPrice 18–22, NativeLogsRun 79–89, LogsCommittedPrice 12–16 and ByteComparePrice 15–22.

## Calls and rollback

For CALL, CALLCODE, DELEGATECALL and STATICCALL, let d count extra delegated resolution targets, w count newly warmed accounts, and m be the smaller of the return length and caller output capacity. Let a count the child's still-active journal records at settlement. Records already undone by a descendant are excluded.

| Path | Visits excluding the caller continuation |
|---|---:|
| CALL failure branch before entry | 1 |
| Early refusal after account resolution | 4 + d + w |
| Empty code, successful entry and settlement | 15 + d + w |
| Entered bytecode, committed | 14 + d + w + 3q(m) + child execution |
| Entered bytecode, rolled back | Same expression with the actual failed child execution, plus 4 + a |

The direct warm setup costs 12 visits. Four cover the opcode, prelude, account read and warmth check. Eight cover the registry, transfer, two journal records, frame, world, environment and buffers. Settlement and copy completion add two. A generic rollback of k records costs k + 2 visits and 2k + 2 ticks. A failed entered call undoes two transfer records plus a child records. Account warming occurred before the checkpoint.

**Worked example.** A warm direct call with zero output capacity enters a child that executes PUSH0, PUSH0, SSTORE, PUSH0, PUSH0, REVERT. Assume sufficient gas and a writable frame. The child costs 4 + 3 + 1 = 8 visits and leaves two active records. The total from the CALL through resumption is 12 setup + 8 child + 2 settlement + 6 rollback = **28 visits**. This excludes preparing the caller's arguments and any later opcode.

Sources include NativeRecursivePlan 483–556, NativeCallProgramPrice 146–156, NativeCallResolvedProgramEntryPrice 15–23, NativeCallResolvedEntryPrice 15–22, NativeCallReturnBounds 56–63, NativeCallEmptyMetrics and Zoltraak.Journal.Rollback 52–69.

## Creation and deletion

Let i and o be initcode and installed runtime byte lengths, r the number of reset storage rows and a the child's active records. The construction charges the following visits for CREATE and CREATE2.

| Path | Visits |
|---|---:|
| Early refusal | 1 |
| Target collision | 8 + q(i) |
| Installed | 24 + q(i) + q(o) + 2r + child execution |
| Entered but failed settlement | 26 + q(i) + 3r + a + child execution |

The opcode and setup cost 20 + q(i) + 2r. Successful settlement adds 4 + q(o). Failure adds one settlement visit and a rollback of r + 3 + a records. SELFDESTRUCT costs 5 + h + 2s, where h counts enabled erase checks across sender and beneficiary and s counts the rows processed by those erase loops. Both optional loops pay for their done visits.

Many exceptional paths use a failure component and the common fault component, totaling two visits. These include the modeled stack, gas, invalid jump target and storage failures. Direct INVALID, undefined bytes and the dedicated CALL and SELFDESTRUCT failure branches use one. Caller rollback remains separate.

Sources include NativeCreateProgramEntryPrice 19–43, NativeCreateMetrics 28–39, 155–166 and 195–200, NativeCreateCollisionPrice 14–23, StorageResetRun, NativeSelfdestructResources 28–36, StorageEraseOptional, StorageEraseRun, NativeEndingCore 239–244 and NativeWorldEnding 168–176.

## Precompiles

These figures replace the child execution in the call formula. Add setup, settlement, output copying and applicable rollback separately.

| Funded handler | Child visits |
|---|---:|
| ECRECOVER, BN add, map to G2 | 6 |
| BN multiply, map to G1 | 5, 4 respectively |
| Point evaluation, P256 | 8, 7 respectively |
| BLS G1 add, G2 add | 10, 18 respectively |
| Identity | 2 + 3q(n) |
| SHA256, RIPEMD160 | 2 + 4⌊(n + 72) / 64⌋ |
| BLAKE2F with valid input | 9 + 2 × rounds |

A fixed handler pays one wrapper, one visit per input row and one kernel. The entire kernel has unit weight here. A six-visit ECRECOVER cannot be priced like six ADDs without a backend tariff. The [unsupported variable handlers](Morglir.md#what-the-public-theorem-buys-us) have no supported construction price in this table.

Sources include NativeCallFixedAccounting 60–67, Zoltraak.Precompiles.FixedKernel, NativeCallResolvedLinearAccounting 37–58, DigestStreamPrice and NativeBlakePrecompileMetrics.

## Whole-frame overhead

For the StartupWorldComponentCost construction, add the following to the recursive execution count E. Define A, S and T as the account, storage and transient row counts. Let P be the sum of the metadata, code record and preimage table lengths. For each code object j let Lⱼ be its byte length and Iⱼ the number of decoded instruction starts. Let H be the full state-tree worker cost.

**Total visits = E + 21 + A + S + T + P + H + Σⱼ (5 + Iⱼ + 4b(Lⱼ)).**

The 21 includes 14 fixed startup, history, epoch, environment, buffer and ordering visits, plus seven fixed bootstrap and code traversal visits. The code-object hash traversal appears twice in this constructor. Registry loading scans instruction starts. H depends on the actual trie and final rows. Each selected encoded node opening of length n costs 1 + b(n) before other tree work. Charging a fixed number of visits per SLOAD for authentication would lose path sharing.

Sources include StartupWorldComponentCost 17–51, StartupEpochPrice 27–39, CodeBootstrapPrice 25–36, CodeObjectsPrice 20–25, CodeRegistryPrice, CodeLoaderPrice, CodeHashPrice 18–22 and OpeningTreeTariff 23–34.

## Implications for our IRs

For a visit-count optimization, compare the three visits per copy chunk with a fused copy component, and measure how much CALL setup the frame manager can absorb. For a RAM optimization, measure the two SSTORE records and the accesses they cause on rollback. Compare using identical observable behavior and account for any extra ports or wider messages.

To report percentage shares on a workload, record the actual opcode paths, lengths, warmth, child outcomes, active undo counts and startup inventory. Charge each child once and keep global authentication separate. To obtain weighted shares, sum the component-specific tariffs instead of assigning one to every visit. The archive supplies the pricing functions. No representative trace or calibrated tariff was supplied with this request.
