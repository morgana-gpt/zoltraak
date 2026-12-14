# Morglir component ID distribution

**1,311 distinct IDs have a registered body.** Of these, 813 are in the two-byte opcode region and 498 are outside it. CALL-family opcodes occupy 292 dispatch IDs. The three ordinary memory opcodes occupy another 99. Together they account for 391 of 707 dispatch IDs for defined bytes (55.3%).

[Per-byte CSV](Morglir-opcodes.csv) · [One row per installed ID](Morglir-ids.csv) · [Dynamic visit costs](Morglir-costs.md)

## Counting rule

Count each numerical address once if the final directory selects a component instead of the default unavailable predicate. Include exceptional cases, aliases at distinct addresses, and registrations whose predicates may be impossible in a valid run. Exclude unused addresses. A reserved address need not have an installed component. Of the 65,536 possible opcode addresses, 64,723 select the unavailable fallback.

This is a static inventory of the [supplied archive](Morglir.md#scope-of-the-review). No published Morglir commit was available to verify. I enumerated the directory rules from source and cross-checked helper addresses against the match arms and ranges. I did not prove reachability or run a workload. Components at different addresses may have identical port shapes, and matching shapes may still implement different constraints.

## Dispatch IDs

The address is 256 × descriptor + opcode. The CSV gives all descriptor sets in hex. Each defined byte has a registered FF failure variant. Some variants may never be selected. For instance, STOP has a failure entry even though its ordinary form requires no operands or gas.

| Opcode group | Bytes | IDs per byte | Dispatch IDs |
|---|---:|---:|---:|
| CALL, CALLCODE, DELEGATECALL, STATICCALL | 4 | 73 | 292 |
| MLOAD, MSTORE, MSTORE8 | 3 | 33 | 99 |
| CREATE, CREATE2 | 2 | 8 | 16 |
| JUMPI | 1 | 4 | 4 |
| JUMP, TSTORE | 2 | 3 | 6 |
| SLOAD, SSTORE, BALANCE, EXTCODESIZE, EXTCODEHASH | 5 | 3 | 15 |
| BLOCKHASH, BLOBHASH, KECCAK256, MCOPY, LOG0–4 | 9 | 3 | 27 |
| Pure opcode family including PUSH0–32, DUP1–16 and SWAP1–16 | 95 | 2 | 190 |
| Remaining defined bytes including STOP, INVALID and SELFDESTRUCT | 29 | 2 | 58 |
| Undefined bytes with individual exceptional bodies | 106 | 1 | 106 |
| **Total** | **256** | | **813** |

The 33 PUSH bytes account for 66 IDs, DUP for 32 and SWAP for 32. SSTORE has an ordinary path, a zero-refund-delta specialization and failure. The [earlier visit count](Morglir-costs.md#fixed-costs) describes the ordinary path selected by the native constructor.

## Why CALL has 73 IDs

Each of the four opcodes has its own copy of the following grid. The four resolution cases are direct, probe, delegated with a previously cold target and delegated with a previously warm target.

| High byte | Selection | IDs per opcode |
|---|---|---:|
| 00–1F | 4 resolutions × 2 warmth states × 2 commit decisions × code or empty | 32 |
| 40–47 | Early refusal by resolution and warmth | 8 |
| 80–8F | Fixed precompile by resolution, warmth and commit decision | 16 |
| 90–9F | Variable precompile by the same choices | 16 |
| FF | Failure | 1 |

A separate prelude has 4 resolutions × 2 warmth states × 2 refusal decisions per opcode. Including these 16 IDs gives **89 per opcode and 356 across the family**. Precompile bodies, settlement and frame services are counted separately. The fixed and variable dispatch variants select a class of precompiles. They are not replicated once per handler.

## Helpers and shared components

For attribution, a dedicated helper is a family explicitly specialized to one opcode. The CSV leaves the opcode field blank for infrastructure and families shared by several opcodes. This classification uses directory structure, without inferring exclusive reachability.

| Dedicated helpers | IDs |
|---|---:|
| CALL family preludes | 64 |
| MCOPY forward and backward loops, each with 9 step shapes and done | 20 |
| KECCAK256 entry, two full-block variants and seven tails | 10 |
| SELFDESTRUCT erase | 6 |
| CREATE and CREATE2 address and prelude | 4 |
| EXTCODECOPY warm and cold prefixes | 2 |
| **Dedicated total** | **106** |

| Shared or infrastructure group | IDs |
|---|---:|
| Paired trie workers 206, node openers 25, key hashes 2 and key order 4 | 237 |
| Fixed runtime 27, fixed kernels 9, additional signature kernels 2 and variable precompiles 19 | 57 |
| Byte and word sources, stores and source-copy loop | 19 |
| Code hash, objects, parser, image initialization and registry | 18 |
| Frame, environment, buffers, world and clone helpers | 16 |
| Creation target, birth, settlement, lifecycle and storage reset | 14 |
| Account lookup and warming, transfer, settlement and empty call | 6 |
| Shared Keccak permutation and byte comparison | 6 |
| Transaction helpers 13, journal 4, startup 1 and common fault 1 | 19 |
| **Shared and infrastructure total** | **392** |

The 206 paired trie IDs come from two roles, account and storage. Each role has a leaf, an entry, an untouched case and 5 opening modes × (3 nonbranch cases + 17 branch arities). The shared Keccak permutation and the source and store helpers reused by MCOPY are counted only once. The transaction overlay also reuses the four journal addresses.

## Vectorization implications

* **Memory is the first candidate for grouping.** The 96 successful alignment IDs have five memory port shapes when grouped within each opcode. MLOAD has aligned and crossing reads, MSTORE has overwrite and crossing read-modify-write, and MSTORE8 always reads and writes one word. A variable offset selector could combine lanes, at the cost of more byte-selection constraints. Keeping the three failure IDs would give 8 IDs instead of 99 if these shapes can each share one body.
* **CALL has 64 entered variants per opcode.** In the call program the port index depends on commitment because rollback adds a port. Check whether resolution, warmth and execution mode can be selected as data within each commitment class. Different predicates and fixed pointer constants still need verification.
* **Measure packing per ID.** For lane width W and observed counts nᵢ, separate batches use Σᵢ ⌈nᵢ/W⌉ vectors. Occupancy is Σᵢ nᵢ divided by W times that vector count. Compute it again after grouping compatible IDs. Zero-count IDs contribute no partially filled vector under this model. A backend that preallocates capacity per ID also pays for unused IDs. Static counts alone cannot distinguish these costs.

## Source map

Within the archive, the main opcode rules are in Zoltraak.Catalogue 20–39, 69–184 and 198–208, Zoltraak.Invalid 8–15, Zoltraak.Directory 160–264 and 386–412, Zoltraak.Calls.Directory 13–31, 91–111 and 135–160, and Zoltraak.Create.Directory 10–18 and 45–65. The helper overlays are in Zoltraak.Directory 270–382, Zoltraak.Precompiles.Directory 37–51, Zoltraak.Driver.Directory 62–90, StateTree.SharedDirectory 23–82, StateTree.SharedOrderDirectory 14–26 and StateTree.SharedRuntime 12–16. The shape comparison uses Zoltraak.Calls.Program 39–57, Zoltraak.MemoryOpcodes 40–91 and Zoltraak.Memory.
