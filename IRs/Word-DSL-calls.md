# CALL packets and account scopes

This document pins the shared interfaces for the direct Word DSL CALL-family migration. The [packet constructors](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/CallProtocol.lean#L16-L92), [account-history constructors](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/AccountProtocol.lean#L17-L99) and [gas helper](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/CallGas.lean#L17-L84) are published and typecheck. One zero-value, nonnative, nonempty CALL/CALLCODE/STATICCALL entry body and its fixed cold-frame provider are implemented and checked below. Two warm/cold ordinary-code resolution bodies now connect real account/warmth providers to that entry. Preparation, the remaining resolution domains, delegation, value transfer, native dispatch and the other entry outcomes remain separate work. Formal Lean equivalence proofs are outside this implementation pass.

## Definitions

### EVM call

An **EVM call** is a CALL, CALLCODE, DELEGATECALL or STATICCALL operation. Its **parent frame** is the suspended EVM execution context. Its **child frame**, when allocated, has its own stack, RAM and cold fields. A Word DSL pure helper invocation uses `Source.calls` receipts and does not itself allocate an EVM child frame.

### Code owner and storage owner

A **code owner** identifies immutable code and its precomputed bitmap, as defined in [Code loading](Word-DSL-code-loading.md#code-objects-and-commands). A **storage owner** is the 160-bit EVM account address whose storage the child accesses. CALLCODE and DELEGATECALL retain the parent's storage owner. CALL and STATICCALL select the target address. Code delegation can select another code owner without changing the storage owner.

### Persistent epoch

A **persistent epoch** is a full 64-bit VM label naming one initialization of a storage owner's persistent slots. It is independent of code owner, transaction scope and account nonce. Account metadata key 2 stores the current epoch in its fourth word. Initial epoch labels belong to block admission; CREATE allocates a fresh label using a monotone counter that rollback never rewinds. Reverting an account update restores its previous epoch field; later CREATE must not derive a label as restored_epoch + 1, because that could reuse storage from an orphaned epoch.

### Transaction scope

A **transaction scope** is a fresh proof-local label below 2³¹, shared by that transaction's frames. It separates transient storage, warmth, original snapshots and lifecycle markers between transactions. It is not an EVM transaction hash, nonce or persistent epoch. Original-snapshot admission fixes the storage owner's transaction-start epoch, even if its current epoch later changes.

### Block scope

The **block scope** is literal zero in account kind 16. Its account-field histories continue across transactions in the same proof. Account scope is never copied mechanically from a caller's persistent epoch. The [account constructor fixes that literal](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/AccountProtocol.lean#L17-L26).

### CALL packet

A **CALL packet** is one mandatory resource tuple sent by a preparation/resolution source and received by the next phase. Its named expressions can reuse existing registers or affine views. Packet coordinates are not a physical component-input layout, additional committed registers, or chiplet port images. Exact tuple arity participates in the resource schema, so the compact packets do not silently accept the older layouts.

## Account fields and cold context

Account kind 16 uses the storage owner's address, block scope zero, and these 256-bit keys. The other three key limbs are zero.

| Key | Four-word payload | Meaning |
| ---: | --- | --- |
| 0 | balance limbs | Current 256-bit balance. |
| 1 | hash limbs | Current 256-bit code hash. |
| 2 | nonce, code owner, code size XOR existence flag·2³², persistent epoch | Code size occupies the low 32 bits; existence is a canonical bit at position 32. The epoch is full 64-bit VM lifecycle metadata, separate from on-chain RLP fields and digests. |

The [admission helper](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/AccountProtocol.lean#L52-L61) checks the original full-word code length ≤24576 before packing and checks the existence bit. Admission/deployment must bind that complete length to the actual code object. The [decoder](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/AccountProtocol.lean#L72-L86) uses a low-32 slice and Range33 on the whole packed carrier; it cannot silently reinterpret arbitrary upper bits as code length. Generic loader objects retain their full 64-bit length interface.

Persistent slots in kind 11 use the [persistent epoch](#persistent-epoch). Transaction-local kinds 12, 13, 14, 15 and 22 use the [transaction scope](#transaction-scope). Their meanings are transient storage, slot warmth, account warmth, original storage and lifecycle markers respectively. Refund currently uses the actual frame field 0x103; this interface introduces no alternative KV refund representation.

A continuous block scope also requires actual transaction settlement before the next transaction. Under the selected fork's deletion predicate, settlement writes canonical absent balance/hash and nonce/code/size/existence fields as zero and installs a fresh nonrollback persistent epoch. Later original snapshots use that settled epoch; retired/orphan epochs still close raw histories without representing active-world storage. The internal stored absent-account hash is zero, whereas a retained existing empty-code account has the empty-code hash. The entry fragment below assumes its resolved packet and proves neither that settlement nor its admission coverage.

The [four-word cold field 0x102](https://github.com/morgana-gpt/zoltraak/blob/ebaeaacd19269841be3b13a44404ff0eb52d587e/ZoltraakEVM/ZkEvm/WordDsl/StorageContext.lean#L15-L88) is `[owner low 64 bits, owner middle 64 bits, owner high 32 bits XOR static·2³² XOR transaction_scope·2³³, persistent_epoch]`. Its constructor checks the owner high 32 bits, one-bit static flag and 31-bit transaction scope. Its decoder uses two checked slices; packet consumers can decode it without rereading the frame history or inventing a timestamp. No field is added to hot context.

## Requested gas and forwarding

Let G be the complete unsigned 256-bit gas argument authenticated at the stack port. The packet carries R = (G mod 2³²) + 2³²·[G ≥ 2³²], which fits 33 bits. The [source helper](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/CallGas.lean#L21-L37) checks the low slice, ORs every upper bit, and obtains a canonical zero flag through the real zero-test equations. XOR is the same as integer addition for these disjoint packed fields.

For every cap C < 2³², min(G,C) = min(R,C): if G < 2³² then R = G; otherwise both G and R exceed C. No assumption about the unused high gas limbs replaces this check.

After immediate opcode/account/memory charges, let A < 2³² be available gas. The [forwarding helper](https://github.com/morgana-gpt/zoltraak/blob/4b820df833b9e0961cbb46e4ed5831d9c6023c50/ZoltraakEVM/ZkEvm/WordDsl/CallGas.lean#L47-L84) computes C = A − floor(A/64), F = min(R,C), parent retained gas A − F, and child gas F + 2300 when the actual explicit CALL/CALLCODE value is nonzero. The source caller must bind that value-present flag to the authenticated value. The helper checks its canonical Boolean form and the available/child gas bounds. Depth/balance soft failure, exceptional failure and returned-gas behavior still need their actual source bodies.

## Packet fields

The following positions exclude the leading channel word. `Prepared.fields` has exactly 27 coordinates.

| Position | Field | Width / role |
| --- | --- | --- |
| 0 | run | 64-bit execution identifier. |
| 1 | callTicket | Original CALL timestamp identifying this invocation. |
| 2 | clock | Timestamp of the next preparation/resolution phase. |
| 3 | opcode | Checked CALL-family opcode byte. |
| 4–6 | parentFrame, parentCode, parentPC | Suspended parent resource/code owners and cached successor PC. |
| 7 | parentHot | Remaining gas (32 bits), reserved-result stack height (11 bits), paid extent (21 bits). |
| 8–9 | parentCodeSize, parentDispatch | Full semantic byte size; cached opcode byte or exactly shared fault 65536. |
| 10–13 | storageContext | The four admitted 0x102 words defined above. |
| 14–16 | target | Account address as low 64, middle 64 and high 32 bits. |
| 17 | requestedGas | Exact [33-bit requested gas view](#requested-gas-and-forwarding). |
| 18–21 | explicitValue | Full CALL/CALLCODE value; zero for DELEGATECALL/STATICCALL. DELEGATECALL's eventual child value is inherited separately. |
| 22–25 | inputOffset, inputLength, outputOffset, outputLength | Admitted successful byte ranges, each at most 26 bits; an empty range's normalized offset is zero. Original full-width stack arguments remain authenticated before normalization. |
| 26 | failed | Canonical preparation-failure flag. Failure does not authorize the successful range facts. |

Channel 28 prefixes those 27 fields. This replaces 32 legacy payload words by packing hot context and reducing the carried gas argument. It does not add a committed copy of either packed expression.

Channel 29's **resolved packet** appends executed code owner/size, native flag, empty-touch flag, and the original recipient metadata's four words: 35 payload coordinates in total. Entry selects the parent epoch for CALLCODE/DELEGATECALL and original recipient metadata's fourth word for CALL/STATICCALL; no redundant selected-epoch word is carried.

Channel 31's **delegated packet** appends a delegate address's three words and the original recipient metadata's four words: 34 coordinates. The delegated lookup reads code metadata, not the delegate's storage epoch. Separate names replace the legacy slots that alternated between delegate-address limbs and a touch flag.

## Planned source consumers

Preparation authenticates stack arguments and 0x102, pays memory expansion immediately, reserves the zero result slot and caches the parent successor. An optimistic source requires a defined successor. A shared pessimistic source retains successful CALL effects when only the next opcode is undefined; source failure and completed-next-fault remain different cases.

Resolution authenticates account metadata, current target storage epoch and transaction-scoped warmth, performs the actual access/value/account-creation charging, and follows at most one code delegation. Journal appends use one actual common timestamp for all three header/key/previous cells. Lookup warmth occurs before the child rollback mark; value-transfer changes belong after that mark.

Entry checks depth/balance, applies [forwarding](#requested-gas-and-forwarding), allocates a globally fresh child frame where required, and initializes the cold context through `StorageContext.payloadFor`. The selected storage owner/epoch stays separate from executed code owner. Saved parent cells must match the existing [packed return consumer](https://github.com/morgana-gpt/zoltraak/blob/678b9e2b4f81ad2ece5896a49536d4733d7a2d00/ZoltraakEVM/ZkEvm/WordDsl/FrameReturn.lean#L69-L72): field 0x110 stores parent frame/code/size/PC; 0x111 stores packed parent hot, parent dispatch, zero, zero; 0x112 stores output offset/capacity, rollback mark, zero. Those three initial writes share one actual timestamp.

The constructors establish their explicit word/tuple interfaces. Account authentication, admission, settlement and the remaining opcode/native transitions need their actual source producers/consumers. The implemented entry fragment below has a narrower boundary.

## Implemented zero-value target lookup

A **target lookup** consumes a [prepared packet](#packet-fields), accesses the target's account metadata and transaction-scoped account warmth, pays the immediate account-access charge, clears the parent's return data, and emits the next packet. The current [two direct sources](https://github.com/morgana-gpt/zoltraak/blob/14728daf8a5fad439d7d49036806863cb625adcd/ZoltraakEVM/ZkEvm/WordDsl/CallResolutionZero.lean#L21-L105) implement zero explicit value, an existing account with positive code size/owner, and a zero delegation property. They cover ordinary addresses with a nonzero upper 96-bit portion, which excludes every native address in the selected profile. Other low addresses, empty accounts/code, delegation, nonzero value and lookup failure remain separate conformations.

The warm source consumes warmth one and charges 100 gas. The cold source consumes warmth zero, charges 2600 gas and writes warmth one. Each subtracts from the packed hot carrier immediately and checks the carry at bit 32, so a low-gas borrow cannot silently change stack height or paid memory extent. The exact OR of the two upper address limbs is checked through AND plus affine XOR; no independent nonnative flag is guessed. The metadata decoder checks Range33 and its low-32 slice, then requires existence one and positive code size. The original full code size and its code-object binding remain admission obligations, as described under [account fields](#account-fields-and-cold-context).

Both sources read actual parent return-descriptor/size histories and replace them with zero at the lookup clock. The descriptor's namespace and the three high return-size limbs are literal zero rather than unused advice. All metadata, warmth, code-property and parent-field timestamps strictly precede the lookup clock. The next packet advances the clock by one and retains the original recipient's full persistent epoch.

The cold source consumes the actual owned journal head and one header/key/previous triple that is zero at a common earlier timestamp. It writes a kind-14 header for the target and transaction scope, key zero and previous value zero, and advances the head once. This append precedes the child's saved rollback mark. A failed child consequently retains the target warmth added by its parent's lookup; a later enclosing rollback may still undo that earlier entry. The warm source makes no journal append or head access.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Warm ordinary-code lookup | 49 | 74 |
| Cold ordinary-code lookup | 55 | 89 |

These are local source geometry counts, not new fixed chiplet families or an end-to-end EVM speed estimate. Account metadata, code properties, return fields and journal values are resource tuples; they do not require separate read/write service components.

Three complete WHIR proofs connect warm CALL, cold CALLCODE and cold CALL with an undefined first child opcode to the implemented [entry](#implemented-zero-value-entry), actual fixed cold provider, child STOP/shared fault, packed return, copy completion and parent STOP. Actual account-field/warmth declarations and journal head/triple declarations close those histories. Their external authority consists of the admitted raw account/warmth facts and one channel-108 head authorization; individual account/warmth or journal cell endpoints are not left external. Seven fresh forged provider/scope/epoch or missing-provider proofs reject, and 45 source-admission guard cases reject. The cold failure proof retains journal mark one and warmth one.

This checkpoint starts at a valid prepared packet and existing parent/code snapshots. It does not establish preparation, account/MPT authentication, the admitted VM code-object binding, settlement or whole-block allocator admission. Its retained replay and exact provenance are in `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-resolution-zero-v1`.

## Implemented zero-value entry

The [actual entry source](https://github.com/morgana-gpt/zoltraak/blob/7cc13c3b23b7975853312d52be29016f8c567be1/ZoltraakEVM/ZkEvm/WordDsl/CallEntryZero.lean#L78-L194) covers zero explicit value, nonnative execution and nonempty code for CALL, CALLCODE and STATICCALL. It consumes a channel-29 resolved packet, reads the parent's depth and the first code word, checks depth and its owned allocator endpoint, forwards gas, and initializes a fresh child. It retains parent storage owner/epoch for CALLCODE and selects the original target owner/epoch for CALL/STATICCALL. STATICCALL and inherited static mode set the child's static flag. The transaction scope passes through the exact 0x102 decoder/constructor.

The code owner stays separate from storage owner. The reserved parent result slot and prepared calldata/output ranges are accepted packet obligations, rather than account-resolution facts proved by entry. The source carries the packed parent hot word directly into 0x111, replacing only its gas field by retained gas. Public zero stipend leaves forwarded gas as an affine view; it creates no ADD-by-zero result. Fixed slices and CodeByte already enforce the relevant local widths, so the body omits their duplicate range predicates.

The source initializes all thirteen child cold cells at one actual timestamp, inlines their receive-zero/send-value histories, and issues `[113, run, child_owner, final_clock]`. It also emits the actual RAM/stack declaration demands and the child's continuation marker. A defined first byte enters that opcode; an undefined byte enters the single shared fault with zero child gas. There is no component per fault byte.

### Fixed cold-frame profile

The [profile provider](https://github.com/morgana-gpt/zoltraak/blob/7cc13c3b23b7975853312d52be29016f8c567be1/ZoltraakEVM/ZkEvm/WordDsl/ColdFrameDeclarations.lean#L16-L48) consumes that exact initialization authorization. It declares zero initial histories for keys 0x30, 0x33, 0x34, 0x36, 0x3D, 0x100–0x104 and 0x110–0x112, consumes their final histories, and checks each final timestamp ≤ final_clock. Its public fixed key set needs no key advice, lookup, ordering or uniqueness circuit. Other cold addresses receive no authorization from this profile.

The current generic word provider is already sparse. The specialized profile removes its explicit key/order/limit/cursor work and fits the exact set into one visit; this is not a comparison against 275 mandatory cells in that word provider. The generic provider's meaning is unchanged. The measured local source geometry is 80 primary words / 166 arithmetic image words for entry and 81 / 65 for the cold provider. Resource-permutation images are separate from these arithmetic images; these counts are not a proving-time result.

### Allocator boundary

The entry fragment starts from its owned `[27, next_owner]` endpoint, checks positivity/overflow and separation from the parent owner, and emits the successor. Block-wide freshness additionally requires one canonical nonrollback stream or explicitly disjoint admitted ranges across transactions/runs. A new run label alone cannot reset freshness, because owner/epoch resource keys may omit that run. Root admission and coverage of all allocator sources remain outside this fragment proof.

### Connected validation and remaining obligations

The [five complete WHIR proofs](https://github.com/morgana-gpt/zoltraak/blob/88138aa46a0f7eec85cd872d5c6cc765a4ff2962/benchmarks/word-chiplets/call-entry-zero-validation.json#L1-L58) cover CALL, inherited-static CALL, CALLCODE, STATICCALL and an undefined first child opcode. Each closes actual entry allocation, the thirteen writes and their real profile provider, zero-size RAM/stack anchors, child STOP/shared fault, the existing success/failure return body, real zero-copy completion/resume and parent STOP. The fault case additionally closes the actual rollback-done/after-rollback path. No child cold-cell facts or initialization authorization are supplied externally.

The CALLCODE case uses parent epoch 2⁶⁴−2 while CALL/STATICCALL use original recipient epoch 2⁶⁴−1. All retain transaction scope 9. Locally valid forged cold scope/epoch promises and removal of the cold provider reject. The checkpoint proves these actual source relations and their matching resource tuples; it assumes the valid resolved packet, existing parent state, first-code history and initial allocator/journal endpoints. It proves no account resolution, root/transaction admission, settlement, cross-run freshness or native-precompile execution.

Retained source fixture, independent replay inputs and driver are in `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-entry-zero-v1`. Preparation, the remaining account/delegate resolution cases, nonzero-value transfer/touch cases, DELEGATECALL's inherited caller/value, empty-code/soft-failure entry and native dispatch remain concrete source work. The target-lookup checkpoint above additionally connects the ordinary warm/cold domain to this entry.
