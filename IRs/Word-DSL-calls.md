# CALL packets and account scopes

This document describes the direct Word DSL CALL interfaces, implemented source families and their authority boundaries. Successful flows within the [implemented target-lookup domain](#implemented-zero-value-target-lookup) cover zero explicit value for CALL/CALLCODE and the six-argument DELEGATECALL/STATICCALL family, with shared preparation/fault bodies and actual inherited-context DELEGATECALL entry. The later sections distinguish implemented conditional proofs from account/code authentication, root admission/settlement and remaining target/value/entry domains. Formal Lean equivalence proofs are outside this implementation pass.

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

## Source phases and remaining cases

Preparation authenticates stack arguments and 0x102, pays memory expansion immediately, reserves the zero result slot and caches the parent successor. An optimistic source requires a defined successor. A shared pessimistic source retains successful CALL effects when only the next opcode is undefined; source failure and completed-next-fault remain different cases.

Resolution binds actual account metadata, current target storage epoch and transaction-scoped warmth, performs the actual access/value/account-creation charging, and follows at most one code delegation. Journal appends use one actual common timestamp for all three header/key/previous cells. Lookup warmth occurs before the child rollback mark; value-transfer changes belong after that mark.

Entry checks depth/balance, applies [forwarding](#requested-gas-and-forwarding), allocates a globally fresh child frame where required, and initializes the cold context through `StorageContext.payloadFor`. The selected storage owner/epoch stays separate from executed code owner. Saved parent cells must match the existing [packed return consumer](https://github.com/morgana-gpt/zoltraak/blob/678b9e2b4f81ad2ece5896a49536d4733d7a2d00/ZoltraakEVM/ZkEvm/WordDsl/FrameReturn.lean#L69-L72): field 0x110 stores parent frame/code/size/PC; 0x111 stores packed parent hot, parent dispatch, zero, zero; 0x112 stores output offset/capacity, rollback mark, zero. Those three initial writes share one actual timestamp.

The constructors establish their explicit word/tuple interfaces. Account authentication, admission, settlement and the remaining opcode/native transitions need their actual source producers/consumers. The implemented entry fragment below has a narrower boundary.

## Implemented zero-value preparation

A **preparation** consumes the actual CALL-family opcode control and stack arguments, authenticates the parent storage-context payload, charges memory, reserves a zero result cell and emits a [prepared packet](#packet-fields). The [direct constructor](https://github.com/morgana-gpt/zoltraak/blob/f5c20aed574a09eb5c94669e8e3bfcc7a26238e4/ZoltraakEVM/ZkEvm/WordDsl/CallPrepareZero.lean#L67-L197) produces four optimistic bodies: CALL/CALLCODE with a literal-zero value argument, or DELEGATECALL/STATICCALL with no value argument, each within the paid extent or with memory growth. The existing opcode control carries the next byte address to fetch; preparation caches the fetched byte and advances that address once for the parent's eventual resumption. These bodies require a defined fetched successor.

The seven-argument layout reads requested gas, target, value, input offset/length and output offset/capacity. CALL and CALLCODE share the checked opcode and use literal zero at the actual four-limb value stack port, allocating no unused value advice. DELEGATECALL/STATICCALL use six arguments. The target port retains all 256 bits, while its address deliberately selects only the low 160 bits. Requested gas retains all 256 bits until the exact [33-bit view](#requested-gas-and-forwarding) is computed. Successful lengths are scalar low words with literal-zero upper stack limbs and a checked 26-bit range.

The [range construction](https://github.com/morgana-gpt/zoltraak/blob/4b29759d129a34a1d756a24968d92d5fb4556e0b/ZoltraakEVM/ZkEvm/WordDsl/CallPrepareZero.lean#L24-L52) preserves arbitrary full 256-bit offsets when length is zero. Its canonical zero-test flag gates checks on every upper offset bit. Nonempty ranges therefore use the complete admitted offset; empty ranges emit effective offset zero. The complete rounded extent is (effective_offset + length + 31) >> 5, which is zero for an empty range. No large value is truncated before admission.

The within body checks both complete extents against the old paid extent and makes no memory call. The growth body selects their complete maximum r and makes one real `memory_expand(gas, old_extent, offset=0, count=32r)` receipt. The helper enforces strict growth, the actual 21-bit new extent and full immediate charge C(r) − C(old_extent). Its returned gas is bound by the receipt, rather than accepted as pricing advice. The source packs that gas and extent into hot context immediately. A second range helper and duplicated helper frame are unnecessary.

Every argument index and previous timestamp is checked. Non-result cells retain their actual payload at the CALL timestamp. Only the final argument cell, which becomes the parent result cell, is set to zero; the later return consumer writes the actual result there. Parent context and successor-code histories also advance at the actual CALL timestamp. Account-access gas is charged by [target lookup](#implemented-zero-value-target-lookup), after memory charging.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| CALL/CALLCODE, within paid extent | 98 | 261 |
| CALL/CALLCODE, growth | 101 | 267 |
| DELEGATECALL/STATICCALL, within paid extent | 95 | 251 |
| DELEGATECALL/STATICCALL, growth | 98 | 257 |

Growth rows additionally visit the existing shared memory helper; its frame/images are separate from these caller counts. These measurements are geometry, with no end-to-end speed claim.

Five complete WHIR proofs now start at actual CALL/CALLCODE/STATICCALL control plus argument, parent-context and code histories, then connect preparation, target lookup, account/warmth/journal providers, entry/cold initialization, child STOP/shared fault, return/copy and parent STOP. Both layouts and both memory paths run. Fixtures use arbitrary full-word empty offsets, nonzero ignored upper target bits and a real one-word expansion charge. Nineteen fresh forged value, gas-view, memory-result, provider or missing-provider proofs reject; 121 source-admission guards reject. The retained replay is `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-prepare-zero-v1`.

Account/code authentication, root admission/coverage, settlement and global allocator ownership remain external. Source/quote failures, completed-next-fault preparation, nonzero value and the other entry domains are not covered by these four optimistic sources; the completed-next-fault bodies are described separately below.

### Completed CALL followed by an undefined successor

The [two shared rare bodies](https://github.com/morgana-gpt/zoltraak/blob/f5c20aed574a09eb5c94669e8e3bfcc7a26238e4/ZoltraakEVM/ZkEvm/WordDsl/CallPrepareZero.lean#L189-L197) reuse the complete preparation construction, require the actual fetched successor to be undefined, and cache the single shared-fault dispatch value. One body covers CALL/CALLCODE's zero-value layout and one covers DELEGATECALL/STATICCALL. Undefined bytes receive no individual source IDs.

The rare body computes r = max(old_extent, input_extent, output_extent) and always makes one real `memory_expand` receipt with offset zero and byte count 32r. Its existing empty, within and growth helper conformations cover the rare memory cases. This costs an extra selection compared with optimistic growth, and uses two rare sources across all memory paths without adding a chiplet family. The rare callers use 103 primary / 273 arithmetic images for CALL/CALLCODE and 100 / 263 for DELEGATECALL/STATICCALL; helper geometry is separate.

The cached future fault does not clear gas before the CALL. Target lookup pays its actual account-access charge, entry forwards real gas and the child executes. The saved parent dispatch remains shared fault. After the actual child return, `FrameReturn` combines the returned gas and then clears the parent's low gas field for that dispatch. Copy completion resumes the parent into shared fault. Result writes, warmth, journal ownership and other completed effects are retained until the enclosing frame manager performs its actual rollback.

Six complete proofs exercise memory empty/within/grow, both argument layouts, warm/cold accounts and a failed child before the parent's eventual fault. Every final parent halt has exceptional status two and zero gas. Twenty-six fresh forged value/gas/helper/provider or missing-helper/provider controls reject; 149 source guards reject, including replacing the actual undefined successor with STOP. The four optimistic source objects are byte-for-byte identical to their previous export. Retained replay/provenance: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-prepare-next-fault-v1`.

Nonzero-value successful preparation remains missing; stack, memory-quote and static/access failures are described below. This rare checkpoint has the same account/code authentication, root coverage, allocator ownership and settlement boundaries as the optimistic checkpoint.

### Stack and memory-quote failures

The [three pooled failure sources](https://github.com/morgana-gpt/zoltraak/blob/6ee177a98d101180a9413d97e8137a0fbcbf324b/ZoltraakEVM/ZkEvm/WordDsl/CallFault.lean#L38-L132) cover CALL, CALLCODE, DELEGATECALL and STATICCALL. Their small checked opcode family derives the exact required argument count: seven for CALL/CALLCODE, six otherwise.

The stack source checks underflow or height above 1024. It reads only incoming opcode control, clears gas and enters shared fault at the next clock. It reads no argument, context or code cell and makes no speculative memory quote. Stack validity is checked before either memory-fault source accesses its ranges.

The output-memory source reads the actual full output offset/capacity at their layout-derived stack indices and binds a real failed `memory_quote` receipt. The failed gas zero and failure flag one are literals; the unused quoted extent is the only advice required by that ABI. It does not read input-range arguments.

The input-memory source first binds a successful output quote, then passes that returned gas/extent to the failed input quote. It reads both actual full-word ranges. Output gas/extent and the final unused quote extent are the three required advice words. Empty output ranges retain arbitrary 256-bit offsets. The actual helper receipts reject fabricated failure or pricing claims.

Both memory sources advance only the read argument histories, retaining their original values. They do not reserve a result, cache a successor or perform account lookup. Exceptional control retains incoming PC/height/paid extent and clears gas before shared fault. These are sufficient stack/memory reasons for exceptional halt; they do not implement static-value violations or insufficient account-access gas.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Pooled stack failure | 19 | 47 |
| Failed output quote | 32 | 56 |
| Successful output then failed input quote | 48 | 76 |

A complete 95,984-byte WHIR proof connects thirty-two actual fault attempts: sixteen stack-domain failures and sixteen output/input unfunded/geometry quote failures across the four opcode bytes. The latter use the real quote helpers and the actual shared-fault terminal. Four fresh forged quote, missing-helper or status proofs reject; 240 source-admission guards reject. Root admission and whole-EVM coverage remain external. Retained replay/provenance: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-fault-v1`.

### Static-value and access-gas failures

The [static-value source](https://github.com/morgana-gpt/zoltraak/blob/4b92a142e1db55cee94aa5571ce84add0db9c00e/ZoltraakEVM/ZkEvm/WordDsl/CallFault.lean#L132-L180) applies only to CALL (0xF1). It checks the complete seven-argument stack bounds, reads the actual third-from-top value and actual cold field 0x102, and requires a nonzero full 256-bit amount with static bit one. An exact OR across all four limbs prevents repeated nonzero limbs from cancelling. The other six unchanged arguments are not read. It preserves the two read payloads, advances their real timestamps and enters shared fault with zero gas before any memory quote, code fetch or account effect. CALLCODE is excluded from this static-value rule in the selected semantics.

The [access-gas source](https://github.com/morgana-gpt/zoltraak/blob/4b92a142e1db55cee94aa5571ce84add0db9c00e/ZoltraakEVM/ZkEvm/WordDsl/CallAccessFault.lean#L14-L42) consumes the exact valid zero-explicit-value prepared packet. One checked slice obtains its transaction scope. It reads the target's actual canonical warmth bit and proves gas < 100 when warm or gas < 2600 when cold. The read strictly advances the prior timestamp and preserves the warmth payload; using an unchanged timestamp would let the alleged read cancel as a free tuple self-loop. No metadata/code read, warming update, journal append or allocation occurs. The source directly emits exceptional frame halt at the next clock.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| CALL-only static-value failure | 31 | 60 |
| Zero-transfer account-access gas failure | 29 | 24 |

One complete 115,512-byte proof connects eight cases: four static-value failures and four actual opcode-preparation/memory-growth-to-access-failure chains with the typed warmth provider. Cases include a nonzero top value bit, identical nonzero value limbs, maximum valid stack height/scope, zero gas, and gas immediately below the warm/cold threshold. Cold warmth stays zero. Six fresh forged warmth/context/value/opcode or missing-authority proofs reject; fifty-six source guards reject. The three prior fault source objects remain byte-for-byte unchanged. Retained replay/provenance: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-static-access-fault-v1`.

Successful nonzero-value transfer, the other resolution/entry domains, root admission/coverage, code/account authentication and settlement remain separate work. The access-failure source does not claim the nonzero explicit-value pricing rules.

## Implemented zero-value target lookup

A **target lookup** consumes a [prepared packet](#packet-fields), accesses the target's account metadata and transaction-scoped account warmth, pays the immediate account-access charge, clears the parent's return data, and emits the next packet. The current [four direct sources](https://github.com/morgana-gpt/zoltraak/blob/9bf34e9166541ef267e03bfb556007040f16e8f7/ZoltraakEVM/ZkEvm/WordDsl/CallResolutionZero.lean#L22-L127) implement zero explicit value, an existing account with positive code size/owner, and a zero delegation property. The original high-address variants require a nonzero upper 96-bit portion. Rare low-address variants now check exact native-set nonmembership as described below. Together they cover every nonnative address in the selected profile. Empty accounts/code, delegation and nonzero value remain separate conformations; access-gas failure is implemented above.

The warm source consumes warmth one and charges 100 gas. The cold source consumes warmth zero, charges 2600 gas and writes warmth one. Each subtracts from the packed hot carrier immediately and checks the carry at bit 32, so a low-gas borrow cannot silently change stack height or paid memory extent. The exact OR of the two upper address limbs is checked through AND plus affine XOR; no independent nonnative flag is guessed. The metadata decoder checks Range33 and its low-32 slice, then requires existence one and positive code size. The original full code size and its code-object binding remain admission obligations, as described under [account fields](#account-fields-and-cold-context).

Both sources read actual parent return-descriptor/size histories and replace them with zero at the lookup clock. The descriptor's namespace and the three high return-size limbs are literal zero rather than unused advice. All metadata, warmth, code-property and parent-field timestamps strictly precede the lookup clock. The next packet advances the clock by one and retains the original recipient's full persistent epoch.

The cold source consumes the actual owned journal head and one header/key/previous triple that is zero at a common earlier timestamp. It writes a kind-14 header for the target and transaction scope, key zero and previous value zero, and advances the head once. This append precedes the child's saved rollback mark. A failed child consequently retains the target warmth added by its parent's lookup; a later enclosing rollback may still undo that earlier entry. The warm source makes no journal append or head access.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Warm high-address lookup | 49 | 74 |
| Cold high-address lookup | 55 | 89 |
| Warm low-address lookup | 51 | 89 |
| Cold low-address lookup | 57 | 104 |

These are local source geometry counts, not new fixed chiplet families or an end-to-end EVM speed estimate. Account metadata, code properties, return fields and journal values are resource tuples; they do not require separate read/write service components.

Three complete WHIR proofs connect warm CALL, cold CALLCODE and cold CALL with an undefined first child opcode to the implemented [entry](#implemented-zero-value-entry), actual fixed cold provider, child STOP/shared fault, packed return, copy completion and parent STOP. Actual account-field/warmth declarations and journal head/triple declarations close those histories. Their external authority consists of the admitted raw account/warmth facts and one channel-108 head authorization; individual account/warmth or journal cell endpoints are not left external. Seven fresh forged provider/scope/epoch or missing-provider proofs reject, and 45 source-admission guard cases reject. The cold failure proof retains journal mark one and warmth one.

This checkpoint starts at a valid prepared packet and existing parent/code snapshots. It does not establish preparation, account/MPT authentication, the admitted VM code-object binding, settlement or whole-block allocator admission. Its retained replay and exact provenance are in `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-resolution-zero-v1`.

### Exact low-address native exclusion

The selected semantic registry is explicit: [nativeAddress](https://github.com/morgana-gpt/zoltraak/blob/6080ee46b8d0868abe1bff278476c38be2fbeec1/ZoltraakEVM/ZkEvm/EVM/Frames.lean#L6-L7) is true exactly at addresses 1 through 17 and 256. This is the declared semantic set, independently of which accelerators are implemented. The [older circuit matcher](https://github.com/morgana-gpt/zoltraak/blob/6080ee46b8d0868abe1bff278476c38be2fbeec1/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L22-L28) agrees.

A **low address** has zero upper 96 bits in its actual 160-bit EVM address. The remaining low word a is a full unsigned 64-bit value. For that domain, nonmembership is exactly (a < 18) = (a = 0), together with a ≠ 256. The [rare classifier](https://github.com/morgana-gpt/zoltraak/blob/9bf34e9166541ef267e03bfb556007040f16e8f7/ZoltraakEVM/ZkEvm/WordDsl/CallResolutionZero.lean#L52-L62) uses the existing unsigned comparison and exact zero tests. Its [two assertions](https://github.com/morgana-gpt/zoltraak/blob/9bf34e9166541ef267e03bfb556007040f16e8f7/ZoltraakEVM/ZkEvm/WordDsl/CallResolutionZero.lean#L111-L127) enforce that condition. Zero is therefore allowed; native 17 and 256 are excluded.

The upper two address coordinates are literal zero in the incoming/outgoing packet and account/journal tuples, so the rare caller allocates no unused upper-address advice or duplicate high-word range check. Bits 160 through 255 of the original stack operand remain authenticated at preparation and are discarded by the actual address conversion. Those discarded bits cannot turn a native address into an ordinary high address.

Both original high-address source objects remain byte-for-byte unchanged. The low variants reuse the same metadata/code-property reads, immediate account charge, return-data clearing, warmth update and pre-child cold journal append. No native execution, empty-code/touch case, permission primitive, channel or packet shape is added.

Ten complete WHIR proofs connect warm/cold low targets 0, 18, 255, 257 and 2⁶⁴−1 through real preparation, typed account/warmth/journal providers, ordinary or DELEGATECALL entry, actual child execution and packed return. All original operands contain nonzero discarded high bits. Every declared native address rejects; separate discarded-high-bit inputs for 17 and 256 still decode to native addresses and reject. Forty-eight false proofs reject, including flipped computed membership flags while the resource statement stays unchanged; 272 source guards reject. Retained replay, exact native set and runtime provenance: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-low-address-v1`.

The account/code authentication and root/allocator authority boundaries remain unchanged. Empty-code and touch/lifecycle behavior require their separate reference-based boundary before implementation.

## DELEGATECALL and inherited context

### Zero explicit value and inherited CALLVALUE

A **zero-explicit-value packet** has `explicitValue = 0`. CALL/CALLCODE use this packet when their actual value argument is zero. DELEGATECALL and STATICCALL have no value argument, so their packet field is also zero. DELEGATECALL's inherited CALLVALUE is independent of this field and may be nonzero. It causes neither a new value transfer nor a 2300-gas stipend.

The [shared six-argument preparation](https://github.com/morgana-gpt/zoltraak/blob/f5c20aed574a09eb5c94669e8e3bfcc7a26238e4/ZoltraakEVM/ZkEvm/WordDsl/CallPrepareZero.lean#L67-L72) explicitly checks that the opcode is DELEGATECALL (0xF4) or STATICCALL (0xFA). Both use requested gas, target, input offset/length and output offset/capacity. Immediate memory charging, result reservation, full gas-view construction and completed-next-fault handling remain shared.

The [specialized entry](https://github.com/morgana-gpt/zoltraak/blob/f5c20aed574a09eb5c94669e8e3bfcc7a26238e4/ZoltraakEVM/ZkEvm/WordDsl/CallEntryZero.lean#L82-L131) consumes the same resolved packet shape and initializes the same thirteen-key cold profile. It additionally [reads the parent's actual CALLER/CALLVALUE histories](https://github.com/morgana-gpt/zoltraak/blob/f5c20aed574a09eb5c94669e8e3bfcc7a26238e4/ZoltraakEVM/ZkEvm/WordDsl/CallEntryZero.lean#L187-L206), strictly advances their timestamps, and preserves their parent payloads. The inherited values are reused directly in child initialization; they are not guessed as independent child values.

| Child field | DELEGATECALL source |
| --- | --- |
| ADDRESS / storage owner | Parent storage owner from the admitted packed context. |
| CALLER | Actual parent field 0x33: 160-bit address with a literal-zero fourth limb. |
| CALLVALUE | Actual parent field 0x34: all four 64-bit limbs. |
| Persistent epoch | Parent's full 64-bit epoch, independently of recipient/code metadata. |
| Static flag / transaction scope | Parent's actual one-bit static flag and 31-bit transaction scope. |
| Executed code | Resolved target code owner and complete code size. |

This preserves the distinction between storage owner, caller, code owner, persistent epoch and transaction scope. In particular, inherited CALLVALUE can be nonzero in an inherited static context because this operation transfers no new value. No cold key, CALL packet coordinate, channel or hot field is added. The specialized body directly uses parent owner/epoch/static views instead of the ordinary entry's conditional muxes.

| Current source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Shared DELEGATECALL/STATICCALL preparation, within | 95 | 251 |
| Shared DELEGATECALL/STATICCALL preparation, grow | 98 | 257 |
| Shared DELEGATECALL/STATICCALL preparation, next fault | 100 | 263 |
| Specialized DELEGATECALL entry | 83 | 155 |

The ordinary entry remains 80 / 166. The shared preparation adds one opcode carrier, one checked field power and its membership assertion relative to the former STATICCALL-only bodies. These are geometry measurements; no end-to-end speed claim is made.

### Intentional source-key replacements

For exactly the suffixes `within`, `grow` and `completed_next_fault`, the canonical source key prefix changes from `opcode_STATICCALL_0xFA_prepare_` to `opcode_family_DELEGATECALL_0xF4__STATICCALL_0xFA_prepare_`. These three former literal-STATICCALL objects are replaced, rather than retained alongside the shared family. Their fixtures must now supply the actual `source_opcode` field, including 0xFA. The exact replacement map is retained with the new replay and published result metadata. Earlier artifacts keep their original source keys, dimensions and commit provenance.

All three CALL/CALLCODE preparation objects and the ordinary CALL/CALLCODE/STATICCALL entry object remain byte-for-byte unchanged. `CallPrepareZero.components` still has six bodies; `CallEntryZero.components` now has the ordinary body and the specialized DELEGATECALL body.

### Connected inherited-context validation

Eight complete WHIR proofs pass: the five prior ordinary opcode traces under the explicit key migration, plus three inherited-context traces covering warm lookup, cold lookup with real memory growth, and a completed parent next-fault. Each DELEGATECALL child executes actual CALLER and CALLVALUE getter components into genuinely declared stack cells before STOP and packed return. The trace therefore closes the reads and stack writes as well as the cold initialization promises.

The parent caller differs from both storage owner and target; the inherited CALLVALUE is nonzero; parent epoch is 2⁶⁴−2 while original recipient epoch is 2⁶⁴−1. Inherited static mode and transaction scope are preserved. Thirty-nine fresh forged inheritance/state/helper/provider or missing-history proofs reject; 208 source guards reject. Ordinary source records stay unchanged except for the three named replacements. Retained replay, replacement map and exact runtime provenance: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-delegate-v1`.

Account/code authentication, root admission/coverage, global allocator authority, settlement, successful nonzero explicit-value calls and native/empty/delegated targets remain separate work. The zero-explicit-value depth-limit outcome is implemented below.

## Depth-limit soft failure

A **soft failure** here returns a zero CALL result and continues the parent. The [pooled source](https://github.com/morgana-gpt/zoltraak/blob/22296882c1dc2746079c9ca1fc36d4e4e88767ef/ZoltraakEVM/ZkEvm/WordDsl/CallDepthSoftFailure.lean#L26-L61) covers the four CALL-family bytes in the zero-explicit-value, ordinary nonnative/no-touch resolved domain, with empty or nonempty code. It authenticates exact parent depth 1024 by consuming the actual cold field 0x104 with that literal payload and a strict prior timestamp. No independent depth advice or comparison is allocated.

Preparation already reserved the zero result cell; lookup already cleared return data, paid the account-access charge and established warmth. The soft source preserves those effects and resumes the actual cached parent dispatch/PC/hot at the next clock. No child is allocated. A single mask preserves all hot fields for ordinary dispatch, or clears only the low gas field for cached shared fault. The cached dispatch is checked to be an eight-bit byte or exactly shared fault. Existing cold warmth journal entries remain owned; this phase appends none.

The generalized body uses 36 primary words and 34 arithmetic port-image words. It makes one depth-history interaction and no allocator, new channel, result/return-data write, caller/value read, code fetch or memory-helper call. The already incurred preparation and lookup costs remain separate. The empty-code extension intentionally removes only the previous nonempty-code guard and updates its input-role text; it keeps the same source name and packet interface instead of introducing a duplicate depth body.

Eight retained nonempty-code WHIR traces have been replayed through this generalized source. They cover every CALL-family byte with normal/fault continuations, real warm/cold lookup, real growth where applicable, typed account/warmth providers and actual journal declarations. They finish at parent STOP or shared fault, preserve result zero, and retain post-lookup gas until a cached fault discards it. Six fresh forged depth/result/gas/dispatch/warmth or missing-history proofs and 56 source-admission guards reject. The original checkpoint remains at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-depth-soft-v1`; the updated regression is retained with the empty-code checkpoint below.

Root/account/code admission, global reachability, successful nonzero-value balance/transfer cases and the remaining native/empty/delegated-code domains remain outside this checkpoint.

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

Retained source fixture, independent replay inputs and driver are in `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-entry-zero-v1`. Nonzero-value preparation, the remaining account/delegated-code resolution cases, nonzero-value transfer/touch cases, native entry, touched empty-account effects, nonzero-value soft failures and native dispatch remain concrete source work. The no-touch empty-code extension is described below. The target-lookup checkpoint above additionally connects the ordinary warm/cold domain to this entry.

## Implemented empty-code completion without lifecycle touch

An **empty-code completion** is successful zero-explicit-transfer execution
with native flag zero and complete executed code size zero. It still checks
actual parent depth below 1024. The [boundary review](Word-DSL-call-empty-code-plan.md)
records the reference's lifecycle limitation and the separate touched/native
cases; code size zero alone does not prove absence of a deletion touch.

The [two shared lookups](https://github.com/morgana-gpt/zoltraak/blob/22296882c1dc2746079c9ca1fc36d4e4e88767ef/ZoltraakEVM/ZkEvm/WordDsl/CallEmptyCode.lean#L33-L143)
authenticate original metadata with literal complete code size zero and the
actual 256-bit balance. Their checked opcode selectors, existence bit and
exact zero tests prove touchesOpcode·exists·nonceZero·balanceZero = 0.
Thus CALLCODE/DELEGATECALL, absent accounts, positive nonce and positive
balance can pass; existing empty CALL/STATICCALL targets requiring a touch
cannot. Three conjunction words implement the exact OR of balance limbs,
so repeated nonzero limbs cannot cancel. Full-address native exclusion checks
all upper 96 bits and precisely the selected low set 1–17 plus 256.

Warm and cold lookup pay 100 or 2600 immediately, preserve packed height and
paid extent, and retain the actual account/return-data/warmth histories.
Cold lookup appends the real warmth undo triple before any entry decision.
No code-property or first-code-word history is needed on this zero-size path.
All four prior nonempty lookup source records remain exactly unchanged.

The [direct completion](https://github.com/morgana-gpt/zoltraak/blob/22296882c1dc2746079c9ca1fc36d4e4e88767ef/ZoltraakEVM/ZkEvm/WordDsl/CallEmptyCode.lean#L149-L199)
authenticates the actual parent depth and the reserved zero result cell at
the original CALL ticket, writes one, then resumes the cached parent. No gas
is consumed by empty code and zero explicit transfer has no stipend, so
post-lookup gas stays unchanged. Cached shared fault alone clears gas while
preserving the completed result write and other effects. There is no child,
allocator, cold profile, forwarding computation, copy or return receipt.
Depth 1024 uses the existing generalized soft-failure body and keeps zero.

| Source | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Shared warm empty-code lookup | 69 | 124 |
| Shared cold empty-code lookup | 75 | 139 |
| Direct empty-code completion | 40 | 55 |
| Generalized depth-limit soft failure | 36 | 34 |

Twelve complete WHIR proofs connect actual preparation, memory charging,
account/warmth providers, cold journal declarations and parent STOP/fault.
Eight successful traces cover all four bytes, warm/cold access, normal/fault
continuations, depth 0/1023, absent/positive-nonce/positive-balance targets
and zero-balance CALLCODE/DELEGATECALL. Four traces authenticate depth 1024
and retain result zero. The retained eight nonempty-depth traces also pass.
Across both replays, 27 fresh false proofs, 309 source guards, 36 exact native
exclusions and four required-touch cases reject. Provider/history and derived
zero-flag forgeries are checked. These are correctness and layout results,
with no proving-speed claim. The retained replay and exact runtime provenance
are `/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-empty-code-v1`.

Account/code authentication, root admission/settlement, touched existing-empty
accounts, original-target native/sticky effects and nonzero
transfers remain explicit work. The no-touch lookup rejects its touched
complement; it does not silently skip that state transition.

## Implemented one-hop code delegation

The [one-hop phase specification](Word-DSL-call-delegation.md) describes four
additional zero-explicit-transfer bodies: warm/cold original designation
lookup and warm/cold ordinary destination lookup. A genuine namespace-7
property and original metadata of complete size 23 bind the whole destination
address; no packet Boolean substitutes for that derivation. Both actual
access charges precede entry's EIP-150 cap. The second lookup selects raw
destination code once, retaining original recipient metadata/storage epoch
and never inspecting the destination's own designation property.

Ten complete connected proofs cover real CodeFinalization property closure,
all four CALL bytes, self-delegation, A→B→C without following C, inherited
context, empty/depth outcomes and a cap-binding maximum gas request. All
24 reused prior source records remain exactly unchanged. Two later bodies add warm-native destination to empty code and pooled
delegated-access OOG in nine more connected proofs, preserving all 52 reused
source records. Account/code-root
authority, actual hash accelerator, root admission/settlement, touched and
nonzero-transfer domains remain separate work. The complete one-hop
family now has six sources, with no new resource channel or chiplet.
