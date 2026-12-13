# Jaune as a reference for IR4

**Recommendation.** Keep IR4 as the resource and context language. Add a deterministic replay specification above it for proof purposes. A new compiler pass is unnecessary until we need to compile that specification directly. The application relation in IR4 permits multiple outcomes, so the lowering equivalences alone cannot prove determinism.

The reference is [skbaek/jaune at 0f94f09](https://github.com/skbaek/jaune/tree/0f94f095e23802f6f9b0f09d276c642e31e2bb94). From the repository root, run the optional check with

```sh
sh ZoltraakEVM/Reference/check.sh
```

The script fetches the pinned source into an ignored reference cache. It applies [the Lean 4.36 patch](../ZoltraakEVM/Reference/lean436.patch), installs a matching mathlib lockfile, builds the Jaune library root and checks [JauneBridge](../ZoltraakEVM/Reference/JauneBridge.lean). The patch updates Lean and mathlib from 4.35 and renames induction cases in proofs. The ordinary ZoltraakEVM build has no Jaune dependency. Consensus, native benchmarks and upstream fixture suites are outside this check.

## Where to relate executions

[Jaune's frame run](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/FrameRun/Basic.lean#L120-L144) records a call tree with ordered continuations. Its [adequacy theorem](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/FrameRun/Adequacy.lean#L103-L122) connects complete runs to the executable interpreter and gives a unique exit from an identical full starting frame.

For a simulation, a normal step maps to local transitions. A spawning step saves the caller **after preparation**, together with the pending operation and resume PC. Entry can complete immediately, including for precompiles. Otherwise recurse into the child. [Settlement and resume](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/MessageCall/Parts.lean#L116-L218) determine whether the child commits. Successful execution of a creation frame can still fail during code deposit. Resume can itself halt the caller.

| Jaune data | Proposed IR4 representation |
|---|---|
| PC, gas, frequently read flags | Hot state on tickets |
| Caller, recipient, value, input and code handles | Cold fields or hot fields when access frequency justifies it |
| Frame stack and memory | Local Stacklet and RAMlet |
| World state, transient slots and rollback-sensitive substate | Transactional keys plus explicit settlement rules |
| Read trail and other surviving bookkeeping | Ordinary keys or an append-only history with explicit merge rules |
| Prestate observations | Typed queries to authenticated immutable data |

[Frame.State](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/MessageCall/Frame.lean#L8-L39) separates these lifetimes. In particular the [trail](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/MessageCall.lean#L58-L86) survives failures, but its read sets omit order and replies. The warm-access sets have different rollback behavior. A mutable read must consult prior writes and rollback. The [original slot](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/MessageCall/State.lean#L127-L139) also depends on transaction-local creation history.

## Root agreement versus execution agreement

Fix the code of the replay, fork, transaction and all non-state inputs. The queries distinguish absent accounts from present accounts and expose nonce, balance, code and individual slots. Account data and code can affect which slots get read. For a mid-transaction frame the original transaction state and prior execution must also be bound.

1. [given_reads](../ZoltraakEVM/ZkEvm/ReadAgreement.lean#L15-L30) proves that two completed adaptive scripts which agree on common queries have identical transcripts and results. Their first differing reply would have to answer a query both made. No equality of access sets is assumed.
2. [frame_collision_or_determinism](../ZoltraakEVM/Reference/JauneBridge.lean#L27-L68) applies this reasoning to Jaune's interpreter. For canonical prestates sharing a root, either the chosen observable agrees or a shared query has conflicting replies and two distinct inputs to Keccak with equal hashes in the evidence for those two openings.
3. The second theorem requires a simulation to the same replay script, complete opening evidence and binding of conflicting openings to a collision. **Those obligations remain open.** The result concerns an observable such as exit status, return data and a write delta. A post-state root also needs an authenticated update theorem. Agreement on read keys alone cannot establish equality of all private untouched state.

[Root comparison](../ZoltraakEVM/Reference/JauneBridge.lean#L70-L79) proves the first hash split directly against [Jaune.State.root](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/Transaction/Parts.lean#L1792-L1795). Equal root preimages still require a proof through [trie encoding](https://github.com/skbaek/jaune/blob/0f94f095e23802f6f9b0f09d276c642e31e2bb94/Jaune/Machine.lean#L481-L563), including inline children, hashed children, key hashes, absent paths, account RLP, code hashes and nested storage tries. There is no assumption of global Keccak injectivity.
