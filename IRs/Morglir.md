# Morglir and the three IRs

See the [component breakdown by opcode](Morglir-costs.md) for component visits, scalar RAM ticks and whole-frame costs.

**Keep the [three IRs](Core.md#deterministic-ir).** Port the small arithmetic and gas lemmas first. Extract the authenticated trie proofs as a separate library. Use Morglir's frame and journal proofs as a specification for our resource implementations. Importing the complete VM would make each opcode depend on a particular physical memory layout again.

## Scope of the review

I reviewed the supplied morglir.tar.gz, SHA-256 `c6d38c10e5467824f0b31834f599fe02d00e823024aa7704a2aa0a24dd787943`. No published Morglir commit was available to verify. Morglir module names and line numbers below refer to that snapshot. I checked selected modules locally. I did not rebuild the full archive or rerun its kernel audit. The public results below describe the statements and proof structure in the source.

The archive contains 3,181 Lean modules under Morglir. I counted distinct local modules reachable by following explicit imports, including the starting module and excluding Jaune and mathlib. The counts measure dependency breadth. Compilation time and proof effort can differ.

| Morglir module | Modules | What the proof depends on |
|---|---:|---|
| Shared.StorageGas | 2 | Natural-number prices and signed refund changes |
| Reference.Native.StorageCosts | 5 | Correspondence to native word arithmetic |
| Zoltraak.Opcodes | 9 | Local operations, stack plans and machine interface |
| StateTree.Spec.Collision | 14 | Evidence along two authenticated paths |
| StateTree.Spec.FinitePatch | 19 | Uniqueness of the updated root |
| Completeness.NativeStorageStoreRun | 414 | Constructing a physical SSTORE run |
| Verification.Opening.RootDeterminism | 1,199 | Comparing two complete public witnesses |
| Completeness.StartupNativeEntry | 3,030 | Constructing a public witness from supported native execution |

## What the public theorem buys us

A public input fixes the initial state root, clean frame inputs including calldata and history, and a commit flag. A witness supplies an accepted startup tree and the literal bindings to those inputs. For fixed configuration and public input, two such witnesses give a common finite frame result and equal final roots, or two distinct Keccak preimages with equal digest. The evidence identifies actual hash uses in the witnesses or canonical empty anchors. The proof allows different private catalogues. See Verification.Opening.PublicInput 12–28, Full 119–128 and RootDeterminism 20–70.

This is the right **target statement** for our frame boundary. Our [current determinism theorem](../ZoltraakEVM/Integration/Lowering.lean#L133-L141) fixes the entire initial resource state. Equal roots alone do not give that hypothesis. Also, equality of two accepted results does not produce an accepted result for an arbitrary native run.

Morglir has a separate construction for Osaka under numeric, layout, finite-state, key-separation and instruction restrictions. The restrictions include credit bounds and exclude certain calls to MODEXP, BN pairing, BLS G1/G2 MSM and BLS pairing. Its entry point is a clean account-code frame. Transaction admission, entry transfer, fees and block processing need their own contracts. See Completeness.StartupNativeEntry 16–75, Completeness.NativeOpcodeSupport 17–37 and Zoltraak.Precompiles.Variable 15–38.

## Where separation saves work

Morglir checks a recursive call tree alongside scalar RAM histories. Each call must resolve to a component with a matching signature. Scalar accesses carry addresses and timestamps. A typical opcode predicate checks code fetch, stack wiring, time, gas, the value relation and the next call together. Even the warm SLOAD construction preserves a physical journal cursor and proves its allocation count unchanged. See RCS.Model 90–112 and 127–174, Zoltraak.Machine 118–134 and Completeness.NativeStepStorageJournal 16–34.

Under our [function witness](Core.md#function-witness), the opcode proves which requests it issues and how their replies determine the result. Under our [resource witness](Core.md#resource-witness), one implementation proves correct replies, rollback and allocation for every history in the protocol domain. Changing the journal layout should then require no changes to the opcode proof.

| Morglir construction | Reuse in our design | Work that remains |
|---|---|---|
| Shared.LocalWords and Reference.Native.WordArithmetic, WordOps | [Pure functions](Core.md#pure-function) for word operations. Reuse the value lemmas and operand order. | Supply the component relation and prove batch correctness. A word identity alone does not constrain interactions between calls. |
| Zoltraak.Opcodes and Machine | Keep the opcode byte, stack arity, PC advance, price and result function. Use [conformations](Core.md#one-shot-conformation) for normal and exceptional paths. | Keep PC, gas and memory extent in the function. Move physical stack base, frame addresses and RAM clock into services. A stack underflow must yield a modeled fault, so check height before a failing stack request. |
| Zoltraak.ExecutionRoute and Code.Basic | Reuse the low opcode byte, high descriptor byte, PUSH padding and instruction-boundary scan. | Bind fetch to authenticated code and PC. The [dispatch reservation](../ZoltraakEVM/ZkEvm/Lowering/Dispatch.lean#L36-L47) must cover all guesses. Morglir restricts the ordinary continuation to 16 bits and checks the fetched opcode at the target. This alone does not establish the cost of a fused fetch and jump. |
| Zoltraak.Calls.Settle and Create.Settle | Use the [frame manager](Core.md#lifetime) for suspension, immutable input, return data, bounded copy and rollback. | The application decides static restrictions, gas, transfer, delegation, rejection and deposit. Resolve creation before committing. Successful initcode can still fail deposit. Preserve the correct parent state at each checkpoint. |
| Zoltraak.Journal.Chain, Progress, Rollback and Pricing | Use a monotone record allocator and a separately rewindable active chain. Child success keeps records available to the parent. | Prove snapshot equivalence once for the transactional service. Count restored records, not opcodes. A suffix of k records takes k undo visits plus wrapper and completion in Morglir. The 2k + 2 scalar ticks are specific to its backend. |
| StateTree.Spec and Reference.Native.TrieAuthenticated | Adapt path authentication, collision extraction and canonical update uniqueness. | Replace old Jaune encodings and connect the actual proof messages to the authenticated paths and writes. |
| RCS.Model, Verification and Completeness | Retain the case inventory and the distinctions between soundness, construction and cost. | Avoid importing the global pointer directory, address banks, clock lemmas and per-opcode tree reconstruction. A permutation of messages alone cannot establish a rooted execution. Prove control connectivity or a decreasing rank where recursive helpers need it. |

## First integration test

Use **SSTORE inside a reverting child**. It exercises pricing, state, frames and rollback with a small observable outcome.

1. Start with a cold slot whose original and current values are 7. Have the parent read it. The slot becomes warm in the parent. Enter a child sharing the storage owner.
2. The child stores zero. For Osaka, with adequate gas and a writable frame, the warm clean nonzero write costs 2,900 gas and adds 4,800 to the signed refund counter. Revert the child. Check that the parent still sees 7, the slot remains warm and the refund change disappears. Gas already spent stays spent.
3. Repeat with the first access inside the child. The write now costs 5,000 gas. After revert the parent sees a cold slot. In a separate run let the child succeed and revert the parent. The root must still discard the child's write.
4. Run the same function witness with the [reference service](Core.md#reference-service) and then a journal service. Compare the same logical results and committed changes. Price each service separately.

Use a transactional row keyed by storage owner and slot, carrying current value, warmth and write metadata. Retain the original value in the row if its initialization is tied to authenticated prestate and account lifetime. Morglir does this in Zoltraak.Storage.Basic 15–35 and 144–172. A cold read can mutate warmth. Put the signed refund and other rollback-sensitive effects under the same checkpoint. Keep authentication evidence for reads even if a child reverts.

The [manager](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L105-L123) already supplies snapshot rollback. The [application](Core.md#deterministic-ir) must put parent-side warming before entry and child-side warming after entry. For deletion and revival keep an explicit storage reset history. A created flag alone can miss a reset and accidentally reuse old storage. StateTree.ResetGap demonstrates this locally. It does not construct a complete startup witness.

## Storage proof boundary

The [authenticated transaction](Roots.md) implements the first three steps below for the [scalar program](Scalar.md). Step 4 is a separate reference comparison.

1. **Bind immutable reads.** Adapt StateTree.Spec.Collision 177–194. Two inconsistent lookups at the same root and path yield a collision on the two actual opening traces. Extend to raw account and slot keys, code bytes, absence and nested storage roots. Check key hashes as well as node hashes. This should discharge [Binding](../ZoltraakEVM/ZkEvm/ReadAgreement.lean#L31-L43) with evidence derived from the supplied openings.
2. **Replay deterministically.** Treat mutable reads as consequences of immutable replies, writes and checkpoints. Apply [agreement on common queries](../ZoltraakEVM/ZkEvm/ReadAgreement.lean#L15-L29) to the immutable queries only. Derive the same observable result and committed write set. Two private maps can still differ at unqueried keys.
3. **Bind the final root.** Adapt StateTree.Spec.FinitePatch 62–74. Under hash functionality on the used evidence, require equal final values on shared paths and unchanged values on paths claimed by just one side. Prove these conditions from the committed writes and reset history. Do storage tries before account tries. On root revert or fault select the initial root.
4. **Relate to Jaune.** The [reference bridge](../ZoltraakEVM/Reference/JauneBridge.lean#L27-L55) still requires a simulation from native frames and correct opening evidence. A separate construction must produce witnesses for supported executions within explicit resource bounds.

## Compatibility checks

The archive pins Lean and mathlib 4.35 and Jaune 210683f34a2378627ce50062e56cddeb81312f2e. I used Lean 4.36 and the project's [optional Jaune checkout](Jaune.md#jaune-as-a-reference-for-ir4). No archive source or dependency was added to the build.

* In an isolated directory, 28 unmodified modules compiled, including Zoltraak.Opcodes, ExecutionRoute, Journal.Progress and Journal.Rollback. This checks those modules only.
* For the arithmetic and storage subset, I narrowed the Mathlib.Tactic import in Shared.RLPSpec to Mathlib.Algebra.BigOperators.Fin and Mathlib.Tactic.NormNum, renamed two induction cases from h to ind, and replaced Jaune.Nat.lo with Jaune.Nat.lowBits in Native.Bytes and Native.WordArithmetic. Native.StorageCosts, WordArithmetic and WordOps then compiled.
* I checked two additional universally quantified equalities against [Jaune's SSTORE row](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/Instructions/Store.lean#L109-L122) instantiated with Osaka rules. For any original, current and new word and either warmth value, the price agrees after negating warmth to obtain coldness. For every starting signed counter the updated counter equals the old counter plus Morglir's delta. Both checks reported only standard Lean axioms. They cover price and refund, excluding stack, sentry, static checks, mutation and settlement.
* Direct imports of Native.ExecUnique, StorageMaps, CallGas and TrieBuilder failed against changed Jaune interfaces. The Keccak bridge also references unavailable names. Missing mathlib artifacts in the prepared cache blocked the unmodified RLP and pricing imports. The trie and public determinism proofs remain source-reviewed candidates.

The next useful milestone is a single opcode proof that survives replacing the reference storage service. Keep Jaune and trie comparisons in the optional reference build until that boundary is stable.
