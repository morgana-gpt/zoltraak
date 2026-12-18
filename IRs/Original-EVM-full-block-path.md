# Original EVM: shortest path to a real block

This is a source and retained-fixture audit, not an implemented block verifier. No execution, native build, proof or new timing was run for it. The quickest candidate uses the original 897-component message/state pipeline and adds real execution-to-witness generation plus a deterministic outer transaction/block verifier. Re-porting the remaining EVM to the newer 415-source catalogue would add work before obtaining realistic occupancy data.

The immediate engineering blocker is witness generation. `MessagePlan` executes an explicitly chosen component recipe; it does not execute arbitrary bytecode. Its checked operations are kernel, copy, scratch declaration, hash, public output, account trie and root auxiliary jobs. It checks local relations and the complete typed message boundary afterward. [message_plan.rs:1–58](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/message_plan.rs#L1-L58), [message_plan.rs:69–125](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/message_plan.rs#L69-L125).

## Pinned execution and corpus boundaries

| Item | Exact input and current status |
|---|---|
| Original component source | `/home/codex/work/evm-message-proof-artifacts/journal-frontier/journal-frontier-circuits.json`, SHA256 `7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`; 855 Lean definitions plus 42 Rust definitions, 897 physical IDs, including 69 unused standalone helpers |
| Compiler/prover for the existing probe | Frozen `74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`; current physical geometry is authoritative, with the previously published historical CSV drift retained |
| Existing complete message compositions | Retained nested CALL success/revert, root CREATE deploy/revert/fault, and repeated child-revert recipes in the `journal-frontier` artifact directory; they are synthetic admitted messages, not signed transactions or full blocks |
| Candidate full Ethereum block | RSP cache block 18,884,864, hash `0x856a86b8144c68fe2888298ceec7c156a338aac13d92d5e3c2460ca49793ed69`, original Shanghai profile; 30 transactions, 4,266,500 recorded block gas, 16 withdrawals |
| Available RSP inputs | Original signed envelopes, target block and parent header, 113 parent accounts, 372 storage slots, 67 code-hash entries including empty code, parent and expected poststate account/storage proof nodes |
| Missing RSP evidence | No per-transaction receipts, execution traces or per-transaction prestates; retained MPT proofs and sender recovery have not been verified by the corpus extractor |
| Scroll bootstrap | Block 5,224,657 transaction 1 has a recorded 14-opcode, 52-execution-gas message. The original signed gas limit is 21,116 and fails the Osaka calldata floor of 21,160. Scroll uses a distinct ZkTrie/L1-fee profile. This is an execution adapter fixture, not the first Ethereum block target. |

The corpus source is pinned to `succinctlabs/rsp-tests` commit `506351502d7ad101f8d1406877e2663742a2219f`, `data/dump.rdb`, SHA256 `6e053034a6ba1e1e99320c610dec9ff1751aac97e587fd251a978ba95e1b75a6`. It is an input fixture, not a fetched independently verified proof. The original extractor and corpus limitations are published at [Real-transaction-corpus.md:3–38](https://github.com/morgana-gpt/zoltraak/blob/5d6c7abfdd1d5d49a5b8658d9702cb8abcfe2ee5/IRs/Real-transaction-corpus.md#L3-L38). The 897-once experiment was deliberately rejecting and cannot serve as a real block execution: [RS64-actual-EVM-once.md:3–12](https://github.com/morgana-gpt/zoltraak/blob/8c3c36b0160099c1fd1a561648a7c5be33ea2201/IRs/RS64-actual-EVM-once.md#L3-L12).

Local corpus file:

`/home/codex/work/evm-message-proof-artifacts/real-transactions/pinned-v1/extracted/rsp-mainnet-18884864.json`

It includes raw RLP node bytes in `accountProof` and `storageProof`, rather than only an unauthenticated value map. Both root endpoints are explicit: parent state root `0x9ee106c5eea70228710b418f54807624b5f1fe88469a5297db814398f289a71e`, final state root `0x1b38d53a1944484c8c7e30177fd4dbde3f622d66a558ffdc786b362eb632595d`. These are claims to verify, not established facts about an accepted local execution.

## Reusable code versus missing generation

`Program::run(id, arguments, advice)` already generates physical frames and recursively executes ordinary/native pure callees. `run_with` can resolve an explicitly checked native witness and retain its frame. The implementation records each actual callee visit; callers should not reconstruct or omit those visits. [program.rs:124–192](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/dsl/program.rs#L124-L192).

There is no generic semantic input gatherer in that API. The imported netlist describes positional input bits, gates, ports, zero constraints and pure calls. It does not label arbitrary input positions as stack operands, gas advice, current account fields or prior history clocks. [circuit.rs:7–67](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/circuit.rs#L7-L67). The maintained storage fixture demonstrates the missing layer: it selects a PUSH conformation, gathers the real code/stack values and timestamps, appends the actual journal frontier where required, then invokes the named kernel. [generate_storage_access.py:35–78](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/benchmarks/evm/generate_storage_access.py#L35-L78).

The proposed adapter has four layers; only the first two require new execution integration:

1. A pinned, offline reference execution produces opcode/frame transitions, before/after operand values, memory/account/storage accesses and actual call/native outcomes. It uses the cached prestate and fails on missing state or block history rather than fetching or defaulting silently. This trace supplies witness advice; it is not a new acceptance predicate for the component proof.
2. A shared resource ledger owns actual cell values, prior timestamps, code handles, frame identities, allocator, journal head/frontier and suspension/return views. Family-specific gatherers select the checked conformation and construct its existing logical argument vector. They compare actual component transitions with reference PC/gas/stack/memory results. A generic interpreter of matrix coefficients cannot replace these gatherers.
3. Existing generated kernels and copy/hash/trie/declaration coordinators produce physical frames and genuine helper receipts. Code loads must use actual hash/scanner completions; CALL/CREATE/rollback must preserve owned continuations and the real journal frontier. Reuse the retained source contracts rather than remapping old physical frame columns.
4. `message_witness::validate` closes local relations and the exact typed boundary. `MessageProofBridge` then adapts that same claim to the backend statement and `pack_frames`/full prover. The bridge adds one anchor and 12 typed boundary adapters; those visits must be counted when measuring a complete admitted-message proof. [message_proof.rs:180–224](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/message_proof.rs#L180-L224), [message_proof.rs:259–343](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/message_proof.rs#L259-L343).

The ledger pattern is already useful: the fixture compares received history cells with its actual current state and requires increasing output timestamps. It is fixture advice generation, with complete matrix/permutation validation as acceptance. [storage_fixture_trace.py:89–147](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/benchmarks/evm/storage_fixture_trace.py#L89-L147). It must be adapted to the exact 897 journal-frontier ABI; the earlier base `Trace` head parser alone predates the four-word frontier record.

The original route already has arithmetic/division/modular/EXP, logs, value CALL, CREATE/deployment, SELFDESTRUCT, hash/copy and paired account/storage-trie components. Reusing them avoids the corresponding new-DSL source migration. The published family map also makes the native gap explicit: identity, SHA-256, RIPEMD-160 and BLAKE2F are implemented, while the full declared native address registry is not. [Concrete-opcodes.md:220–254](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/IRs/Concrete-opcodes.md#L220-L254). The exact retained 897 CSV contains no MODEXP definitions; a newer runtime module is not evidence that this frozen source exports its callers. Actual unsupported native visits must be discovered from execution. They require a real implementation or a separately specified deterministic outer native verifier with exact input/output binding; an admitted private halt is insufficient.

## First target and order

Use RSP block 18,884,864 as the first pinned full-block candidate, but start its authoritative proof prefix at transaction 0. It is type 2, nonce 20,207, gas limit 198,737, 59 calldata bytes, five access-list addresses and twenty keys. It calls a 16,660-byte contract at `0x00000000009e50a7ddb7a7b0e2ee6604fd120e49`; it is not a tiny transfer. Its parent sender nonce equals its transaction nonce, and its original signed bytes already anchor the checked header work. Sender, state and prepayment validity remain to be established.

Transaction 29 looks easier because its recipient has empty code. However its sender is the block fee recipient `0x95222290dd7278aa3ddd389cc1e1d165cc4bafe5`; the parent's balance is not its transaction-29 prestate. It cannot replace transaction 0 without executing the actual preceding state/fee prefix or supplying a separately authenticated per-transaction snapshot. The cache has no such snapshot. A host-derived transaction-29 prefix may be useful as a conditional adapter smoke, with that limited scope explicit.

The existing Scroll 14-step trace can bootstrap the old kernel/ledger adapter if it reduces implementation risk. Its checked new-DSL replay is finite and does not provide an original-897 adapter automatically. Its original 52 execution gas must stay separate from receipt gas and transaction validity. [tiny-replay/trace.rs:106–147](https://github.com/morgana-gpt/zoltraak/blob/37058ba099fb6fc0d79f13fa9b680a11450e2689/benchmarks/real-transactions/tiny-replay/trace.rs#L106-L147).

The smallest useful sequence is:

| Gate | Deliverable | Acceptance or explicit stopping condition |
|---|---|---|
| B0: offline block reproduction | Verify cached MPT inputs; execute all 30 original transactions in order under the original Shanghai profile; derive receipts, state changes, native calls and opcode traces | Missing account/slot/code/history is a reported data gap; no zero default or remote fallback. Compare final state, gas, transaction and receipt commitments, blooms and withdrawals to the original block. This is deterministic execution validation, not a Zoltraak proof. |
| B1: semantic compatibility | Enumerate every actually used fork-sensitive operation and transaction/block rule | The original fixed later-fork circuit profile cannot be relabeled Shanghai. Choose explicit circuit specialization or a checked compatibility domain before claiming a Shanghai execution proof. Matching a final root alone does not discharge the rules. |
| W0: one real prefix | Emit the actual transaction-0 component plan, histories, code/scanner/hash/trie jobs and public message claim | Every chosen conformation and helper visit must exist. Stop at an unsupported native or semantic domain with its exact trace location. |
| W1: closed admitted message | Validate local equations and complete boundary; produce and verify its genuine old Rs64 proof | Old root is the real post-prelude root, not automatically the block parent root. No private history endpoint is admitted. |
| W2: ordered full execution | Repeat W0/W1 through the actual 30-transaction order, threading the allocator and roots | Thread outer prelude → message → outer fee/nonce/refund cleanup explicitly; do not equate neighboring message roots directly across missing accounting. |
| V0: deterministic outer verifier | Verify raw envelopes/signatures/context, actual admission/state transitions, message proofs, receipt/header/withdrawal commitments | This is a potentially non-succinct block verifier. Its algorithms must actually verify the evidence; no authoritative admission flag substitutes for them. |

## Named unchecked obligations

These remain before a full-block claim. They are not covered by a successful synthetic message, by host opcode counts, or by pure header arithmetic.

| Obligation | Required binding |
|---|---|
| F: fork profile | Original Shanghai transaction rules, supported opcodes/precompile gas and native registry, CREATE/deletion behavior and block operations versus the fixed later-fork component library |
| A: signed transaction admission | Original envelope types 0/1/2, canonical encoding, chain identifier, signing preimage/hash, ECDSA recovery/low-s, sender identity, nonce, fee cap/base fee, intrinsic gas, access-list warm-set population and affordability |
| P: prelude state | Authenticate sender/account reads against the current root; derive the post-prelude root, irreversible nonce/prepayment and authoritative admitted message, rather than trusting a supplied channel-89 packet |
| E: execution | Actual opcode and protocol conformation selection, all helper receipts, call/return ownership, journal/clock chronology, code authentication and storage/account histories |
| N: native coverage | Every actually visited precompile has a real checked implementation or an explicitly bound deterministic outer check; no opaque success result |
| S: settlement and transaction chaining | Correct unused-gas/refund cap, sender refund, proposer tip and base-fee burn; rollback retains irreversible effects; deletion/empty state agrees with the selected fork; next transaction starts from the settled root |
| R: receipts and block commitments | Transaction order/root, typed receipts, status and cumulative gas, ordered logs/data/topics, logs bloom, receipt root, header gas and body commitments |
| H: header and non-transaction state | Parent/header linkage and selected execution-header rules, original block context/history, Shanghai withdrawals with amount conversion and state-root effect; consensus finality is a separate trust boundary |
| K: fixed program and proof | Pin the exact original source/compiler/key, include bridge visits, verify every complete proof; local execution does not prove the deferred whole-system semantic refinement |

`AdmittedMessage::normalize` explicitly leaves the transaction prelude upstream. `MessageClaim` fixes admitted data, before/after roots and allocator endpoints, so none of A/P/S/R/H can be inferred merely by concatenating its claims. [admitted_message.rs:130–163](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/admitted_message.rs#L130-L163), [message_witness.rs:12–45](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/programs/evm/message_witness.rs#L12-L45).

## Occupancy output before a full-block proof

Do B0/W0 early enough to make the architecture decision from real work. For each emitted component, persist the source ID/name, exact visit count nᵢ, Boolean row support Gᵢ, matrix terms Mᵢ, witness bits Bᵢ and tuple/native/Keccak/Mul counts. Report Σ Gᵢ ceil(nᵢ/64), actual retained ABC packs, and contributions from nᵢ ≤ 1, 4, 16, 64 versus well-populated components. Count pure callees and resource/trie/declaration visits, not only opcodes. Reference opcode counts are an earlier, separately labeled proxy until actual plan generation and local validation succeed.

Separate execution, witness generation, validation/key setup, full prover, commitment/PCS and verification timings. A conditional real-message proof or a successful host block replay is a useful milestone, but neither should be labeled a signed full-block proof. No additional padding benchmark or architecture rewrite is required to begin these gates.
