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

## Actual all 30 frontend gaps after the closed transaction 0/1/2 cuts

This is a source/data audit of frontend `f501e095105992c6f3dd584d98d16071d68c0c59`, not a witness-generation run. It reads the retained historical Shanghai traces one transaction at a time, plus the resource sidecars. Every input hash matches the existing frontier inventory. Local paths are shared artifacts, not proof authority:

- `/home/codex/work/evm-message-proof-artifacts/block-path/message-host-frontiers-v1.json`, SHA256 `42e93594aea3478f449a5c95b158adec43e7cf9cad8e5048cbefa7ebededb62a`.
- `/home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-replay-v2/transaction-NN.json` and `/home/codex/work/evm-message-proof-artifacts/block-path/rsp-resource-capture-v1/resource-advice-NN.json`.
- Derived location/hash inventory `/home/codex/work/evm-message-proof-artifacts/block-path/all30-frontend-audit-v1.json`, SHA256 `0c25252f3620ceaa57058c0c3ff08205b357d063dc9069bfd8aafd47fe4e5897`. It contains all 30 file hashes and the locations counted below. Exact duplicate account-before snapshots are collapsed only for call classification; no unknown value becomes zero.

Four concrete gaps remain visible from source. They need existing helpers and owned joins, not a new EVM interpreter or new arithmetic primitive.

| Priority | First actual location | Concrete missing frontend work |
|---|---|---|
| 1 | transaction 3 sequence 618, PC 2390, frame 2: DIV by 2^160 | Add exact `integer_divrem256_bucket_3` to the compiled-pure root directory. Buckets 1/2/4 cannot represent this divisor, and the 64-bit conformation cannot match its genuine stack row. The existing certificate already permits the bucket 3 advice site. There are 220 bucket 3 DIV/MOD/SDIV/SMOD instances in the retained traces. |
| 2 | transaction 3 sequence 1660, PC 13027, frame 2: MULMOD with modulus2^256−1 | Certify existing `helper_MULMOD_0x09_integer_256` and narrowly admit its existing `evm_mulmod256` metadata:12 argument/context words and 12 advice words, returning4 result words. A root-list change alone fails the current advice whitelist. All 147 nontrivial modular instances are MULMOD; no ADDMOD extension is needed for this workload. |
| 3 | transaction 8 sequence 1510, PC 626, frame 1: 10^30; then sequence 1521, PC 641:10^15 | Add an owned EXP entry103/104 → existing arithmetic coordinator →106 → source resume join. There are 22 EXP instances outside the direct cases, across transaction 8/10/12/15/19/20. Existing power-two advice covers only its stated domain. |
| 4 | transaction 29: zero opcode steps, actual empty-code root transfer | Generic indexed generation explicitly requires a nonempty trace. Reuse the already authored genuine transaction 29 adapter, but replace its fixed allocator/frame 1 with the actual incoming allocator after transaction 28, regenerate all dependent providers, and replay under the selected source/key. Never reset the global stream. |

The missing bucket 3 root is explicit in the current directory, while its advice shape is already checked. [tx0_entry_prefix.rs:2543–2562](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx0_entry_prefix.rs#L2543-L2562), [component_inputs.rs:335–347](https://github.com/morgana-gpt/zoltraak/blob/48046dade4454142f9d52287146365d40ba127b8/benchmarks/real-transactions/component_inputs.rs#L335-L347).

The modular helper already constrains quotient/remainder through complete integer reconstruction, native product receipts and the remainder bound. Reuse its `Program::run` and existing `integers::witness_advice`; retain raw/compiled closure, arity and canonical-Mul checks. Certifying a name or trusting a host remainder is insufficient. [modular_integers.rs:18–24](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/src/programs/evm/modular_integers.rs#L18-L24), [modular_integers.rs:108–125](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/src/programs/evm/modular_integers.rs#L108-L125), [modular_integers.rs:198–211](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/src/programs/evm/modular_integers.rs#L198-L211).

For general EXP, derive the job from the actual emitted Ready103 and preserve the actual Pending104. Match the coordinator's request/completion exactly, run `helper_EXP_0x0A_resume`, and apply entry/service/resume as one complete ledger transition: the entry temporarily consumes the lower stack endpoint. All private103/104/105/106 packets must cancel. The arithmetic coordinator already runs finite components and constrained product callees. It is not another pure callback. Saved replay also needs actual kernel recipes or a narrow explicit EXP recipe operation: the present `MessagePlan` enum has no EXP operation. [Exponentiation.lean:130–154](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/ZoltraakEVM/ZkEvm/Circuit/Exponentiation.lean#L130-L154), [exponentiation.rs:169–245](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/src/programs/evm/exponentiation.rs#L169-L245), [message_plan.rs:28–64](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/src/programs/evm/message_plan.rs#L28-L64).

The generic empty-trace rejection and dedicated transaction 29 fixed frame/allocator are explicit. [tx0_entry_prefix.rs:2675–2681](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx0_entry_prefix.rs#L2675-L2681), [tx29_message_plan.rs:13–18](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx29_message_plan.rs#L13-L18), [tx29_message_plan.rs:296–313](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx29_message_plan.rs#L296-L313).

### Index order for the next real gates

Locations are sequence/PC. These are statically known absent certificate/job routes, not a claim that no earlier operand-dependent gather issue can occur.

| Indices | Known next missing route |
|---|---|
| 0,1,2 | Actual closed ordinary cuts already generated; guarded/native policy is a separate gate. |
| 3 | bucket 3 618/2390; MULMOD1660/13027. |
| 4,5,6,7 | bucket 3 respectively612,611,610,594 at PC 2390; then MULMOD. |
| 8 | general EXP1510/626; later bucket 3 2126/4680. |
| 9 | bucket 3 723/2390; MULMOD1803/13027. |
| 10 | general EXP1496/626; bucket 3 2902/11139. |
| 11 | bucket 3 613/2390; MULMOD1678/13027. |
| 12 | bucket 3 834/265; general EXP1866/626. |
| 13 | No additional statically known missing family; actual WG remains ungated. |
| 14 | bucket 3 448/5675; MULMOD1986/13027. |
| 15 | bucket 3 768/3728; general EXP2251/1101. |
| 16 | Native1 54/459 is implemented but ungated; bucket 3 633/2390; MULMOD1721/13027. |
| 17 | bucket 3 723/2390; MULMOD1817/13027. |
| 18 | No additional statically known missing family; actual WG remains ungated. |
| 19 | general EXP1446/626; bucket 3 2852/11139. |
| 20 | bucket 3 1271/3786; general EXP40969/20095. |
| 21 | No additional statically known missing family; actual WG remains ungated. |
| 22 | Native1 54/459 is implemented but ungated; bucket 3 602/2390; MULMOD1649/13027. |
| 23 | bucket 3 1902/2390; MULMOD2864/13027. |
| 24 | bucket 3 4446/248; LOG4 at34033/14338 has an existing generic copy/log path, not an identified new job. |
| 25 | No additional statically known missing family; actual WG remains ungated. |
| 26 | bucket 3 2726/2390; MULMOD3688/13027. |
| 27 | bucket 3 4570/5937. |
| 28 | No additional statically known missing family; actual WG remains ungated. |
| 29 | Empty root with no opcode trace: dedicated genuine adapter, dynamic allocator. |

### Existing paths that still require actual gates

All 14 ordinary empty-code calls carry positive explicit value; their observed pre-call balances are positive. There are no empty-zero ordinary calls and no positive-value self-calls in these retained observations. Thus the currently explicit empty-zero and self-transfer exclusions are not known blockers here. Existing positive-empty transfer, positive nonempty distinct-account transfer, cold/warm resolution, CALL/DELEGATECALL/STATICCALL, child STOP/RETURN and root RETURN paths should be reused with genuine trie/current histories. This is a data classification, never permission to seed host account values as resource authority. [tx0_entry_prefix.rs:1732–1898](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx0_entry_prefix.rs#L1732-L1898).

Only transaction 16/22 invoke a precompile: address1, sequence 54/PC 459,128-byte aligned input and 32-byte successful output. The published worker/return path is implemented, not yet an actual native-message gate at this audit checkpoint. It must bind the emitted typed receipts and retain independent cryptographic recovery. [message_native_fragment.rs:95–168](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/message_native_fragment.rs#L95-L168), [tx0_entry_prefix.rs:1554–1729](https://github.com/morgana-gpt/zoltraak/blob/f501e095105992c6f3dd584d98d16071d68c0c59/benchmarks/real-transactions/tx0_entry_prefix.rs#L1554-L1729).

New bytes alone are not missing implementations. Tx3 SIGNEXTEND622/2395, SGT839/2873, SDIV1049/11328, SAR1082/17598, SMOD1087/17605, MSTORE8 9748/248, BASEFEE11170/548, GASPRICE11181/601 and COINBASE11250/710 have existing source families; the division forms can reuse the same magnitude helpers once the appropriate bucket is certified. PUSH/DUP/SWAP width changes, transaction 20 PC 914/201 and transaction 24 LOG4 are likewise candidate/generic-service regressions, not evidence for a new circuit. Actual local checks and complete resource closure must decide readiness. No all 30 witness/proof, timing estimate, Osaka validity or outer transaction/block composition is claimed by this audit.
