# Fixed-key historical overlap: block 18,884,864

The known Shanghai/Osaka differences below can be conservatively excluded
without changing the current guarded key. The outer consumer now conjoins an
extra predicate on the **aggregate counts of the actual verified statement**
after final proof verification. The actual all-30 aggregate and outer runtime
gate now pass, including both independent native recovery checks.
[Recorded gate](../benchmarks/real-transactions/outer-all30-v1/README.md).
This is a bounded historical execution domain, not
a Lean/EVM semantic-refinement proof or Osaka block-validation claim.

## Exact linked population

The policy is only for guarded JSON SHA256
`b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322`,
worker SHA256
`c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff`
and the key whose digest begins `[177, 114, 169, 47, ...]`. It contains
855 cached Lean definitions, 42 historical Rust definitions and appended
ECRECOVER worker 897; the typed boundary bridge has 912 definitions.
The existing verifier pins the complete digest and source bytes, constructs
the statement, then calls the final proof verifier.
[Fixed policy](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/benchmarks/real-transactions/verify_guarded_message_batch.rs#L15-L19),
[actual reconstruction and verification](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/benchmarks/real-transactions/verify_guarded_message_batch.rs#L105-L153).

**The fixed key has no MODEXP handler.** The current Lean library does append
MODEXP admission/engine definitions, but those are later definitions absent
from this cached 855-definition input and its fixed 42-definition Rust tail.
Do not use the live MODEXP formulas as evidence about key 177. Final Osaka
adds a 1,024-byte cap and changes pricing; neither rule needs to be translated
for a historical execution that cannot close a MODEXP request in this key.
Supporting such a request later needs a separately checked execution route.
[Current library append](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/ZoltraakEVM/ZkEvm/Circuit/Library.lean#L76-L80),
[fixed Rust construction](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/circuit.rs#L443-L467),
[fixed ID/name inventory](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed-key-overlap-profile.json#L1067-L1236),
[EIP-7823](https://eips.ethereum.org/EIPS/eip-7823#specification),
[EIP-7883](https://eips.ethereum.org/EIPS/eip-7883#specification).

## Restrictions already in the RCS

| Difference | Existing proof-bound restriction |
| --- | --- |
| Later opcodes, creation and deletion | Every hot-control port has a canonical byte-or-fault-65536 dispatch, then excludes bytes 1e, 49, 4a, 5c, 5d, 5e, f0, f5 and ff. Distinct creation/deletion families are also disabled. This covers current and successor ports, including pooled selectors. |
| Delegated execution | Tag 31 packets and delegation resolver families are disabled. DELEGATECALL f4 remains allowed: inherited context is not EIP-7702 code delegation. |
| Native registry changes | Native tag 30 is constrained to full addresses 1–9. Prepared ordinary targets 10–17 and 256 are excluded; root admission is ordinary CALL only. This excludes KZG/BLS/P256 destinations rather than pretending to implement them. |
| Account deletion semantics | Created/destroyed lifecycle values at keys 0/1 are constrained to zero; CREATE/CREATE2/SELFDESTRUCT cannot dispatch. This avoids exercising the Shanghai/Osaka deletion difference. |

These are added zero constraints, not a host compatibility flag.
[Fixed byte/family lists](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/tools/evm-components/restricted_shanghai_overlay.py#L14-L21),
[all-port guards](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/tools/evm-components/restricted_shanghai_overlay.py#L164-L216).
The unchanged Rust tail is separately required to exclude these control,
native, root and lifecycle protocols by an actual constant differing bit.
[Tail audit](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/restricted_shanghai.rs#L29-L52).

## Native request closure and fallback audit

The fixed raw input has five tag-30 producers: IDs 305, 306, 309, 311 and
789. Its original tag-30 consumers are the following **47** definitions;
appended worker 897 adds the 48th. No address-5/6/7/8 receiver or generic
native failure receiver was found.

| Address | Exact original consumer IDs |
| --- | --- |
| 2 (SHA256) | 435, 436, 481, 482 |
| 3 (RIPEMD160) | 437, 438, 483, 484 |
| 4 (identity) | 378, 379, 380, 486, 487 |
| 9 (BLAKE2F) | 400, 401, 403–434 |
| 1 (appended ECRECOVER) | 897 |

The full ID/name/port inventory is retained in the compact audit metadata.
The 65 apparent dynamic first tags at IDs 583–647 are trie-codec receives:
their bit 6 is affine-literal one under original gate/zero-input facts, whereas
30 has bit 6 zero. Their source selects 76/86. Rust BLAKE uses cursor tag 70,
not its tuple width as a tag; the fixed compiled-tail audit excludes 30.
The compact control map preserves the first tag and checks native padding;
it does not turn tag 30 into ordinary fault tag 2. Thus shared_fault is not a
generic native-request fallback.
[Complete native inventory and disjoint-tag observation](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed-key-overlap-profile.json#L18-L409),
[trie tag selection](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/ZoltraakEVM/ZkEvm/Circuit/TrieLeaf.lean#L39-L45),
[control/native compact-map check](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/circuit.rs#L73-L111).

The proposed policy deliberately zeros **all 111 non-ECRECOVER native
definitions**, including internal hash rounds, so their gas/failure-domain
edge cases are outside acceptance. It keeps root_halt_adapter 485, ordinary
integer multiplication/division and Keccak/trie hashing. ECRECOVER remains
the existing aligned 128-byte → successful 32-byte worker: gas is debited by
3,000 and every exact public receipt still needs independent recovery
validation. Invalid-signature empty output, OOG and other worker domains
remain unsupported. Transaction signatures have a separate low-s rule;
the precompile allows high-s.
[Count groups](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed_key_overlap_profile.py#L17-L28),
[typed receipt/gas and high-s boundary](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/native_receipt.rs#L22-L58).

## Extra verifier-owned public predicates

Conjoin the helper with **final verification of the very same statement**:

1. Match the literal source SHA, worker SHA and full program ID; accept only
   the 912-element statement count vector and its one bridge entry.
2. Require all 123 named IDs to have aggregate count zero: 111 non-ECRECOVER
   native stages, both BLOCKHASH bodies 218/219, shared_fault 196, REVERT
   263–266, failed-return 284/285, soft-entry failure 304 and failed root
   settlement 760/761. These outcome exclusions are conservative for the
   observed all-success fixture, not general Shanghai support.
3. For the complete target, require exactly 30 ordered typed claims, public
   status zero throughout, worker-897 aggregate count two and exactly one
   public receipt at each transaction 16 and 22, with none elsewhere.
4. Verify recovery on those exact public receipt bytes and independently
   bind the ordered claims/admissions to the signed block.

The module takes no accepted/compatible flag and performs no proof
verification itself. It intentionally cannot accept a host replay manifest.
Aggregate counts are proof-bound; the supplied per-message decomposition
is not independently authenticated and must not define this policy.
[Additional predicates](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed_key_overlap_profile.py#L35-L85),
[checked count aggregation](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/message_batch.rs#L74-L90),
[statement reconstruction](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/src/programs/evm/message_proof.rs#L346-L383).

The guarded outer consumer checks the final verifier's digest-bound canonical
statement before calling these predicates. The legacy original897 policy is
explicitly outside this count domain.
[Outer count gate](https://github.com/morgana-gpt/zoltraak/blob/1ffff85d1e19d1bcff36854f9e7fa1740d86bc56/benchmarks/real-transactions/outer_forward_accounting.py#L304-L329).

BLOCKHASH deserves a separate guard: the present admission factory supplies
only the authenticated parent header hash. It does not authenticate arbitrary
ancestors. Zero counts for **both** BLOCKHASH conformations remove that demand
without trusting host opcode counts; otherwise an authenticated ancestor
window is an explicit missing outer input. The constant environment-opcode
family is not a second BLOCKHASH implementation.
[Factory environment](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/benchmarks/real-transactions/derive_message_boundaries.py#L91-L111),
[exact zero-count IDs](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed-key-overlap-profile.json#L410-L430).

## Retention evidence and remaining obligations

The checked host inventory has only the two address-1 native calls and no
BLOCKHASH, REVERT, creation, deletion, blob, transient-storage or MCOPY
execution. This is retention evidence only. At this audit's metadata snapshot,
real guarded WG aggregates for transactions 0–14 also had all 123 proposed
counts zero; the remaining transactions and final verified aggregate were
not yet checked by that metadata snapshot. The later actual all-30 outer gate
checks all 123 zero counts on the final verifier's digest-bound statement,
not on host counts or a per-message decomposition. Any later nonzero count
must reject or prompt a reviewed domain change, never an automatic policy
relaxation.
[Actual host observations](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/benchmarks/real-transactions/rsp-host-replay-v1/summary.json#L34-L64),
[frozen partial-WG observation](https://github.com/morgana-gpt/zoltraak/blob/43f33cf7486892cae760132f17f83bb34076906e/benchmarks/real-transactions/fixed-key-overlap-profile.json#L1043-L1066).

Counts do not authenticate initial warmth, environment, transaction type,
sender/signature, nonce/prepayment, refund baseline/cap, public log preimages,
ordered fee/state transitions, withdrawals or system/header rules. Those
remain deterministic outer-verifier obligations. The historical admission
policy stays Shanghai; the Osaka cap/floor/type-4 rules are not silently
installed. The prior visited-path gas review found no numerical mismatch,
but neither that review nor this exclusion audit closes the general
fork-semantic-refinement obligation.
[Visited gas/refund review](https://github.com/morgana-gpt/zoltraak/blob/c66ff15847c2e234604fbd402608cffe8ac2b282/IRs/Original-EVM-Shanghai-gas-overlap.md#L1-L17).

The original audit changed only metadata and the predicate module. The later
outer integration adds the guarded count policy without changing the source
key, RCS guards, witnesses or runtime. Neither original source pass ran native
compilation, execution or a proof. The subsequent
[all-30 proof](../benchmarks/real-transactions/message-aggregate-all30-v1/README.md)
and [outer gate](../benchmarks/real-transactions/outer-all30-v1/README.md)
record the completed runtime verification separately.
