# Concrete resource components

These components are finite circuits in the [concrete component library](Concrete.md). Each visit constrains scalar inputs, scalar outputs and a fixed number of permutation tuples. A component may call an explicitly named pure circuit. Callee names resolve to unique component IDs and exact argument/result arities when the catalogue is linked. Resource components cannot be called through this pure-function ABI. A visit does not evaluate an arbitrary Lean predicate.

## Execution control

Execution control carries dispatch, run, clock, frame, code, PC, remaining gas, stack height, original code size and paid memory words. The [physical encoding](Concrete-hot-control.md#definition-2-physical-control-tuple) packs gas, height and paid words together: the tuple is (2, dispatch, run, clock, frame, code, PC, packed fields, original code size). The PC points to the byte immediately after the current opcode byte. For PUSH this is the first immediate byte. Other sequential components fetch their next opcode at this PC. Ordinary dispatch is exactly the opcode byte; the selected physical component supplies the conformation and checks its validity. Every successful opcode component forwards or updates the paid memory word count. This is the extent already paid for by memory-expansion charges. The declaration bound for the entire frame may be larger, since RAM lifetime covers the whole execution.

### Hot-context fields and widths

The **hot context** is the execution-control record above. It has ten logical
fields plus the constant channel flag 2. Gas, height and paid memory words share
one 64-bit carrier; each other field retains a separate 64-bit carrier. The
value-width column describes the constrained value, while the
[encoding table](Concrete-hot-control.md#definition-2-physical-control-tuple)
gives the packed bit positions.

| Payload field | Value width in bits | Meaning |
|---|---:|---|
| dispatch | 8 for an opcode; 17 to include shared fault 65536 | The opcode byte to execute, or the shared-fault label. It does not encode a physical component ID or conformation. |
| run | 64 | Identifies the surrounding admitted message execution. Nested frames share it; global environment, journal/log ownership and private protocol joins use it. It is separate from the storage transaction generation. |
| clock | 64 | Current resource-history time. Active accesses use this timestamp; resource protocols such as copy/hash can advance it before the frame resumes. It is not simply an opcode count. Incrementing components check overflow. |
| frame | 64 | Identifies the current invocation. The same ID owns its RAM in namespace 0, stack in namespace 3 and cold fields in namespace 4. It is not an Ethereum account address. |
| code | 64 | Handle of the selected immutable code catalogue: raw bytes, JUMPDEST bitmap and code properties. Code can be shared across frame invocations and need not belong to the storage-context address. |
| PC | 64 | Byte position immediately after the dispatched opcode. It is the first immediate byte for PUSH and the successor-fetch position for ordinary sequential opcodes. The EVM PC opcode returns this value minus one. |
| remaining gas | 32 | Spendable frame gas, with admitted initial frame gas < 2³². Charges reduce it immediately. The signed refund counter is a separate cold field. |
| stack height | 11 | Logical stack length h, with reachable values 0 through 1024. The top backing slot is h − 1 when nonempty. |
| code size | 64 | Original code byte length N. Used by semantic code bounds, CODESIZE and code-copy bounds. It is not a word count or a padded execution extent. |
| memory word count | 21 | Paid RAM extent w in 32-byte words. MSIZE returns 32w; expansion charges compare against w. This is not the frame's final declaration capacity. |

The leading channel flag 2 also occupies a 64-bit slot, but it is a constant
with no variable information. The physical tuple has 9 × 64 = 576 carrier bits
before backend tuple padding, down from 704. Identifiers are generally
forwarded; gas/height arithmetic uses 32/11 bits, and memory-changing components
and their producers maintain the 21-bit extent. The global backend bus width
still depends on longer tuples in other protocols.

The [hot-context review](Concrete-optimization-backlog.md#opt-002-hot-context-size-and-encoding)
tracks remaining field-placement and representation choices. This table and the
[measured packing description](Concrete-hot-control.md#measured-scope) describe
the implemented encoding.

The [logical tuple constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L50-L52)
fixes the source field order; the concrete compiler packs it at the matrix
boundary. The
[gas and height definitions](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L27-L37)
and [memory helper bounds](https://github.com/morgana-gpt/zoltraak/blob/a04395fbf53d2f38c9f62c2f0dd59aa9c3ab8348/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L10-L23)
give the narrower widths.

The hot record contains no stack values, account/storage address, static flag,
transaction generation, calldata/returndata descriptors, call depth or refund
counter. Stack values use resource ports. The other listed context fields live
in the frame's cold store; for example, key 0x102 packs the storage owner,
generation and static bit. The versioned [journal head](Concrete-journal-frontier.md) and global fresh-owner allocator
have separate protocol tokens; they are not fields in this hot record.

### Dispatch and code-fetch behavior

The dispatch label is a private field on the execution-control channel. It is distinct from the physical component ID in a pure-function call receipt. Ordinary labels are bytes 0–255. The predecessor authenticates the next opcode byte and emits that value directly. Every alternative body for that opcode consumes the same byte. A dedicated body uses a constant receive field; a pooled body derives a canonical byte from a private selector and checks its supported family. Permutation equality binds that derived byte to the actual predecessor message. Label 65536 lies outside the byte range and is reserved for shared fault handling; auxiliary protocols retain their separate tags.

Shared opcode handlers accept several checked logical labels through these PermCS ports. The matched label may depend on the witness even though the handler's matrix ID is fixed. The complete resource library uses this PermCS interface; it is not claimed to arise from the RCS lowering that requires witness-independent call sets. Actual named pure-helper calls have constant linked callee IDs, as described by the [constraint-system level](Concrete.md#constraint-system-level).

Names such as `variant_1` and `variant_2` identify physical implementations, not extra wire-label bits. Some private kernel input layouts retain an unused former dispatch-guess position. Those values are ignored and pruned from the actual component witness; they do not enter the control tuple or choose the next body.

Sequential fetches read the [authenticated padded execution view](Concrete-execution-padding.md) in namespace 5. Every performed read checks the old timestamp and advances it; there is no per-fetch PC<codeSize comparison or EOF-dependent cancellation. The loader supplies zero bytes through N+32, so a fetch after the final original byte dispatches STOP from a genuine history. Handle-zero empty entry halts without a ROM read. Entry dispatch, sequential PC updates, PUSH widths and checked jumps establish the bounded execution-control invariant; taken jumps still require destination<N and a valid original JUMPDEST bit.

## Memory history

A memory history belongs to one namespace, one owner and one word index. Its value is a 256-bit word. A history record is the tuple (1, namespace, owner, index, timestamp, value₀, value₁, value₂, value₃), where each value limb is a 64-bit scalar. A declaration sends the initial record. A component receives the previous record and sends the next record. A declaration receives the final record. The global permutation equation connects these visits.

Ordinary reads preserve the value and advance the timestamp. Ordinary writes replace the value and advance the timestamp. The currently registered namespaces are RAM 0, jump-destination bitmap 1, external calldata 2, stack 3, cold frame fields 4, raw code 5, global environment fields 6, journal header 8, journal key 9, journal previous value 10, node buffer 20 and log metadata 21. Code properties use immutable namespace 7. Word-valued KV namespaces 11–14, current account fields in namespace 16, reversible log count in namespace 17, lifecycle flags in namespace 22, immutable original-storage namespace 15 and read-only block/blob history namespaces 18–19 use the longer owner, generation and key tuple described by the [rollback component](../ZoltraakEVM/ZkEvm/Circuit/Journal.lean).

An inactive read can send and receive exactly the same record. Its two contributions cancel from the permutation equation. The [worked source-failure example](Concrete-inactive-interactions.md) shows why no declaration is needed for that dummy record and why its value cannot become an authenticated opcode. The node finalization component therefore selects only the outgoing timestamp. It does not mask all nine tuple words. The [compiler](../src/programs/evm/circuit.rs) also reuses identical port selections within one component.

## Scratch declarations

RAM (namespace 0), stack (3), cold frame fields (4) and log metadata (21)
share one namespace-parameterized anchor and declaration batches of sixteen
and one keys. Their [declaration protocol](Concrete-declarations.md) uses a
cursor on channel flag 107 and the existing demand on channel flag 5.
Namespace membership is checked once at the anchor. Every balanced stream
closes its zero-initial/final memory histories and preserves sorted sparse
keys, limits and final-clock bounds. Immutable nodes retain their separate
channel flag 4 cursor, so they cannot bypass their initialization protocol
through a zero-initialized scratch body.

## Node buffer

A node buffer is an immutable sequence of at most 532 bytes identified by a freshly allocated scalar buffer ID. It occupies at most seventeen 256-bit words in namespace 20 of the [memory history](#memory-history). Within a node-buffer word, byte order is little-endian so that groups of eight bytes directly form Keccak lanes. Conversion from EVM word byte order belongs to the calling component.

Its purpose is to let hash verification and RLP parsing consume the same
encoded trie-node bytes. The buffer contains the preimage; Keccak's sponge
state is carried separately by the hash cursor. See the
[node-buffer flow and sharing explanation](Concrete-node-hash.md#definition-1-node-bytes-and-expected-digest).

The [node components](../ZoltraakEVM/ZkEvm/Circuit/NodeHash.lean) use the following control tuples. Here `run` identifies the surrounding execution, `ticket` labels a request, `buffer` identifies the node buffer and `digest` has four scalar limbs. The [request contract](Concrete-node-hash.md#definition-2-request-allocation-and-response) binds the full digest in the completion, so ticket reuse does not change that claim.

| Flag | Tuple after the flag | Meaning |
|---|---|---|
| 4 | namespace, run, buffer, cursor, limit, final timestamp | Declaration cursor |
| 5 | namespace, run, buffer, limit, final timestamp | Declaration demand |
| 10 | run, buffer, byte size, byte offset, clock, ticket, digest, 25 sponge lanes | Hash cursor |
| 11 | run, ticket, buffer, byte size, clock, four-limb digest | Digest validation completed |
| 12 | run, ticket, digest | Node request |
| 27 | next owner | Shared global allocation counter; also used by frames, code and log buffers |
| 73 | run, ticket, view ID, base offset, byte size, next clock, payload offset, payload size, is-list, source kind, four-limb claim | Authenticated outer-header result |
| 75 | run, ticket, inline size, inline EVM four-limb payload | Inline-node opening request |
| 76 | run, ticket, view ID, size, next clock, source kind, node kind, path length, four-limb path, value offset, value length, four-limb claim | Parsed local node summary |
| 78 | view ID, field index, timestamp, reference kind, inline size, four-limb payload | Readonly parsed-reference history |

### Node allocation

`node_hash_start` receives a [node request](#node-buffer) and the shared global allocation counter `(27, next owner)`. It checks a nonzero fresh owner and byte size between 1 and 532, advances the counter without overflow, starts the hash cursor at offset zero with zero sponge lanes and emits a declaration demand for ceil(byte size / 32) words. Owner zero is reserved for empty views. Memory records omit `run`, so per-run allocation would permit cross-run aliasing; every allocator shares this global channel. The surrounding program supplies and closes its initial/final counter. There is no separate node allocator anchor.

### Node declaration

`declare_node_k`, for 1 ≤ k ≤ 8, declares k strictly increasing keys. Its [declaration cursor](#node-buffer) prevents key reuse across visits. Key and limit constraints use five bits and require 1 ≤ limit ≤ 17. Initial and final values are identical. The fixed maximal scalar timestamp bounds every closing timestamp without a per-key comparator. The buffer's declaration anchor consumes its declaration demand and closes its cursor chain.

### Node hash visit

`node_hash_full_a` reads five buffer words, absorbs seventeen lanes, calls the actual Keccak-f component, advances the offset by 136 and advances the clock by one. Alignment a is fixed per component. A 532-byte buffer permits full-block starts at alignments 0, 8 and 16 modulo 32. It requires at most three full visits.

`node_hash_final_a` handles fewer than 136 remaining bytes, including zero. Its four possible alignments are 0, 8, 16 and 24. Only buffer words containing remaining bytes advance their [memory history](#memory-history). The final-block callee masks unused bytes, inserts Ethereum Keccak padding, calls Keccak-f and returns four native digest lanes. Static byte/limb reversal converts them to the requested low-first EVM digest before comparison. The final component emits the completed-validation tuple. Each fresh buffer starts its private clock at one; active reads check old timestamps and advance the history. This excludes timestamp cycles without sharing an EVM opcode clock.

A completed-validation tuple authenticates one buffer preimage against one requested digest. It does not yet parse a trie path, authenticate an entire account, establish a storage write or compute the updated trie root. The trie cursor and update components must consume these validated buffers and bind every selected child or value to its parsed RLP position.

The four [authenticated outer-header components](Concrete-trie.md#definition-7-authenticated-outer-header) consume this completion, read the same buffer's first word and bind its exact encoded size to the RLP header. They preserve bytes and extend the memory history. Declaration closing timestamps must include all later parser reads, rather than closing the buffer immediately after hashing.

### Parsed reference histories

The [node parser](Concrete-trie-nodes.md#definition-5-reference-history)
declares each decoded child directly as one channel flag 78 history. Its key is the
globally fresh view ID and field index. Metadata and the EVM payload share
one timestamp. Readonly clients preserve the complete reference and advance
that timestamp. The parser sends its initial timestamp 0 record and receives
the promised final record; no additional declaration component is needed.
Branch indices increase through 0…15; an extension uses index 0. Both parse
routes consume the same linear header result, preventing duplicate cache
declarations for one view.

The [inline opener](Concrete-inline-nodes.md) also consumes global 27, reserving
one fresh view ID. Its source bytes remain in the literal claim. It emits no
node-memory declaration demand. Source kind 0 carries an EVM digest, and source
kind 1 carries little-endian literal bytes in four-limb claim.

## Memory expansion

The [memory helpers](../ZoltraakEVM/ZkEvm/Circuit/Memory.lean) take gas g, old word count o, 256-bit byte offset and 256-bit byte count. Their two returned words are remaining gas and the resulting word count. Additional circuit outputs are internal zero guards and are omitted from the call receipt. The opcode component separately charges its base price and copy price where applicable.

`memory_empty` requires byte count zero. It preserves gas and word count and does not constrain the offset. `memory_within` requires nonzero byte count and n = ceil((offset + byte count) / 32) ≤ o. It also preserves gas and word count.

`memory_grow` requires nonzero byte count and n > o. Define C(w) = 3w + floor(w² / 512). The helper computes g′ = g − (C(n) − C(o)), rejects a borrow and returns n. There is no memory potential added to g and no later allowance settlement.

The agreed message profile admits initial frame gas < 2³². Word counts use 21 bits: with initially empty memory, C(2²¹) = 3·2²¹ + 2³³ exceeds that entire gas budget. The maintained inequality C(old) + remaining gas ≤ initial frame gas implies that affordable nonempty ranges fit the checked 26-bit byte operands. The empty-range case retains unrestricted 256-bit offsets.

For growth put d = n − o and r = o² mod 512. The circuit uses C(n) − C(o) = 3d + floor((d(n + o) + r) / 512). It computes one 21×22-bit product with a 43-bit result and a nine-bit remainder product. The complete 35-bit cost is compared with the 32-bit remaining gas before the difference is returned. The 28-bit range sum includes room for rounding and does not wrap.

### Growth by one word

`memory_grow_one` takes remaining gas, old word count o and new word count n. It checks n = o + 1. With r = o² mod 512, its exact charge is 3 + floor((2o + 1 + r) / 512). Only the remainder uses a product, on nine-bit operands. The helper checks the 21-bit word bounds and rejects a gas borrow. Its caller authenticates the byte offset and checks the required range against n.

### Exceptional charge computation

`memory_quote` has the same four inputs as `memory_grow` and returns remaining gas, resulting word count and a Boolean failure flag. It handles existing ranges, growth, empty ranges and failure. A failure means insufficient gas or a nonempty range outside the checked word bound. For a reachable frame, the invariant C(o) + g ≤ the initial frame gas budget < 2³² ensures that such an oversized range cannot be affordable. Empty ranges retain unrestricted offsets. A failure returns zero remaining gas. The returned word count is used only when the failure flag is zero; the exceptional component preserves the old count on failure.

The exceptional opcode component must authenticate the stack offset before treating this flag as an exception. Otherwise a witness could choose an arbitrary offset to manufacture a failure. A pure call receipt binds all four quote inputs and all three results.

### Memory opcode component

The [memory opcode reference](Concrete-memory.md) defines MLOAD, MSTORE and
MSTORE8, their byte order, stack/RAM interactions, alignment cases, immediate
expansion charges, conformations and costs. Their resource ports use the
[memory-history protocol](#memory-history) above; growth uses the shared
[memory-expansion helpers](#memory-expansion). The returned gas and extent must
match actual pure-callee visits, rather than unchecked local result hints.

## Exceptional opcodes and halt

Arithmetic and memory failures use checked [pessimistic components](../ZoltraakEVM/ZkEvm/Circuit/Fault.lean); [division](Concrete-division-opcodes.md) and [modular arithmetic](Concrete-modular-opcodes.md) pool related source failures and completed-next-fault cases. It computes whether the source lacks gas or has an invalid stack height. On that exceptional branch, unused private stack and instruction interactions cancel identical record pairs. Otherwise it performs the ordinary arithmetic/stack transition, authenticates the next instruction and checks that this byte is undefined. Large shifts and large BYTE/SIGNEXTEND indices use bounded shifts and checked selection inside the same pessimistic component.

A memory pessimistic component additionally calls `memory_quote`. When the base gas and stack checks succeed, its offset-stack read remains active even if the quote reports failure. RAM accesses and writes occur only if the quote succeeds. A second RAM word is active only for an unaligned word operation. These checked selectors handle every alignment within one pessimistic component per memory opcode.

Both cases send execution control to the shared fault label 65536 with zero remaining gas. The shared fault component emits a frame-halt tuple. No component is registered for each undefined byte.

A frame-halt tuple is (16, run, frame, clock, status, remaining gas, return-data owner, return-data offset, return-data size). Status 0 means success, 1 means REVERT and 2 means exceptional failure. STOP emits success and preserves remaining gas. Shared fault emits failure with zero remaining gas. Both emit an empty return-data slice. Neither accesses resources, so neither advances the clock or adds Boolean equations. [RETURN and REVERT](Concrete-frames.md) authenticate their stack slice, pay immediate expansion when necessary and emit a frozen view of their retired RAM. Their empty conformation does not read the unused offset.

The [shared CALL-return consumer](Concrete-frames.md#definition-7-parent-resumption) authenticates saved parent metadata, updates its result/returndata fields and merges the child refund on success. On failure it restores the journal to the entry mark. Both paths copy min(returned size, requested output limit) bytes through the shared engine before exposing parent execution control. Three components implement success, failure start and rollback completion; channel flag 26 suspends the continuation during rollback. CALL entry must establish the saved metadata and suspended-child token, as specified in that description. The separate [constructor return protocol](Concrete-creation-return.md) handles deployment and creation failure; [root settlement](Concrete-root-settlement.md) and [public output](Concrete-root-public.md) provide root finalization.

The [efficiency review](Concrete-efficiency.md#memory-charge-width) states the gas and memory bounds and explains why remaining gas alone cannot justify them.

The concrete `frame_gas_admit` kernel checks initial gas < 2³². A linked frame constructor must bind that value, initialize paid memory to zero and maintain the paid-memory inequality. CALL and constructor launch establish the child gas/zero-extent conditions. [Root admission](Concrete-root-admission.md) and [entry](Concrete-root-call-entry.md) establish root gas/zero-extent conditions. The invariant preservation proof remains open; opcode and charge kernels check their scalar carrier bounds.

## Byte-range copies

The [shared copy engine](Concrete-copy.md) uses flags 17–20 for cursors, saved batch continuations, fragments and zero-word batches. channel flag 6 completes a subjob or whole-copy ticket; channel flag 7 saves EVM execution control for resumption. Whole-copy and internal tickets are distinct. Source namespace/owner/index fields still use the ordinary memory-history bus, with one timestamp per visit and coalesced alias cases. The engine and its executable witness coordinator are implemented; the [copy opcode entries](Concrete-copy-opcodes.md) authenticate and charge four opcode families, with [EXTCODECOPY](Concrete-account-opcodes.md) supplying the fifth. CALL and CREATE frame entry/exit are connected. [Literal root input declarations](Concrete-root-input-history.md) and [public output binding](Concrete-root-public.md) provide the authenticated root boundaries; compressed input needs a separate commitment-opening client.


## Inline fresh-owner allocation

channel flag 27 is the global token (27, next owner). Frame launch, nonempty log snapshots, nonempty code loading and node-hash start consume it and increment it inline; there is no allocation service visit. Owner zero is reserved for empty views. One allocator must cover every frame, RAM snapshot, code handle and node buffer in the linked execution, including all runs sharing the memory bus. Entry/finalization must establish and close this allocator. A per-run counter without disjoint owner ranges would not provide global uniqueness because memory-history tuples do not contain run.

## Byte-slice hash and code loading

The [byte-slice Keccak service](Concrete-keccak-slices.md) owns request channel flag 32, cursor channel flag 33 and completion channel flag 34. It reads suspended RAM, immutable calldata or immutable raw code through ordinary memory histories. Request and completion tickets must be unique among a run's outstanding hash jobs. The current execution domain is serial and carries a global advancing clock through its clients. The [KECCAK256 opcode client](Concrete-keccak-opcode.md) saves its execution control under private channel flag 35 and resumes only after the matching digest.

The [code loader](Concrete-code-loading.md) uses flags 36–40 for its request, scanner, hash continuation, copy continuation and hashed ready record. Request kind 3 scans a RAM snapshot without hashing and emits the separate channel flag 44 ready record with no digest. The loader consumes the same global fresh-owner token for every nonempty code handle. Raw code in namespace 5, bitmap words in namespace 1 and properties in namespace 7 have the same immutable owner. Initcode snapshots additionally use RAM namespace 0 with that fresh handle. These lifetimes cover the complete execution; no handle is deallocated or reused.

The loader's hashed ready digest must be matched by a state-authentication or creation client. It does not itself establish an account trie proof. A scan-only ready record supplies a source-bound executable code catalogue for unsalted CREATE and makes no hash claim. The scanner constructs bitmaps before execution; jumps perform one bitmap lookup and never scan code.

The [creation address components](Concrete-creation-address.md) own request channel flag 41 and reply channel flag 42. They build their short preimages directly in scalar/byte wiring, without RAM buffers. [Creation preparation](Concrete-creation.md) emits its suspended opcode packet under channel flag 43.

[Creator admission](Concrete-creation-entry.md) consumes channel flag 43, journals one creator-nonce increment and emits channel flag 45. That increment is before the eventual child checkpoint: child failure preserves it and ancestor failure can restore it. The [creation code clients](Concrete-creation-code.md) save loader and address continuations under flags 46 and 47, then emit channel flag 49 with the source-bound initcode handle and computed target. These metadata stages make no account changes or extra EVM gas charge.

[Creation launch](Concrete-creation-launch.md) consumes channel flag 49, warms the target before the child checkpoint and journals initialization/transfers after it. A constructor owns token (25, run, child, 1); CALL's shorter token is implicitly kind zero after padding, so the two return consumers cannot exchange children. [Constructor return](Concrete-creation-return.md) uses channel flag 50 during rollback and channel flag 51 during runtime-code loading. It installs the real code digest and handle, journals both account fields and then resumes the parent. Empty runtime output skips SetCode and preserves current code fields.

The [identity precompile driver](Concrete-identity.md) consumes native-control channel flag 30 for address 4 and saves its copy continuation under channel flag 48. Its completion emits the existing frame-halt tuple. It consumes no additional fresh-owner token: the child RAM was allocated by CALL launch.

## Native compression protocols

The [SHA-256/RIPEMD-160 drivers](Concrete-hash-precompiles.md) consume native
channel flag 30 for addresses 2 and 3. channel flag 66 carries their hash cursor; channel flag 67 is
a block-load request, channel flag 68 its reply and channel flag 69 the saved compression
continuation. These protocols authenticate suspended source words through
normal memory ports and call the actual named pure compression kernels. The
shared loader accepts namespaces 0, 2 and 5 with checked 64-bit ranges; its
child entry implements CALL's namespace 0 boundary, and separate
[root wrappers](Concrete-root-hash-precompiles.md) admit full-length immutable
input. A final
single-word write retains the output in fresh child RAM and emits halt 16.

The [BLAKE2F driver](Concrete-blake2f.md) consumes native channel flag 30 for address 9
and owns every possible channel flag 70 compression cursor. It accepts namespace 0
or 2 input, loads its fixed 213 bytes and carries original h, message m and
work vector v through its counted round loop. Its finalizer writes two child
RAM words and emits halt 16. The native drivers use the existing frame owner;
none adds an allocation service or a separate read/write component.

## Root execution result

The [root endpoint](Concrete-root-native.md) owns the once-only token
(72, run, root frame) and emits result
(71, run, frame, clock, status, gas, output namespace, output owner, output offset,
output size). The zero-row halt adapter consumes that token and the same
run/frame's ordinary halt, adding RAM namespace 0 to its output view. A child
halt cannot substitute for the root without the corresponding root token.

Root identity consumes its namespace 2 immutable descriptor and that root token
directly, returning the same immutable input view after the exact gas charge.
It neither copies the input into bounded child RAM nor emits a child halt.
Root hash/BLAKE output uses the ordinary halt and zero-row adapter instead.
These are execution endpoints; authenticated root admission, journal rollback,
lifecycle cleanup and final state/output binding are supplied by the enclosing
[root protocols](Concrete-design.md#definition-6-component-family-map).
Their implementations are separate from these endpoint components.

## Standalone Keccak block channels

The [raw full-block wrapper](../src/programs/evm/hash.rs) receives (64, ticket, 25 old sponge lanes, 17 rate lanes) and sends (65, ticket, 25 new sponge lanes). It owns all possible payloads under these two flags. They are separate from native CALL control 30 and delegated account resolution 31. A shorter tuple can equal a longer tuple after zero padding, so different message lengths cannot establish channel ownership. The byte-slice and node components call the distinguished permutation directly and do not use these raw-block flags.

## Reversible namespace selection

The rollback component admits exactly namespaces 11–14, 16, 17 and 22. Namespace 16 is for current account-field changes, 17 for the committed log count and 22 for transaction lifecycle bits. Immutable original storage 15 and read-only history 18/19 are excluded. Headers and previous values must come from the owned journal append protocols; a caller cannot supply a private header as an authenticated undo entry. [Log components](Concrete-log-opcodes.md) implement the namespace 17 append. CALL account writes and lifecycle producers are connected by their respective implementations.


The [canonical journal representation](Concrete-journal-zero.md) keeps all declared slots at and above the logical head zero. Rollback restores the KV word and clears its popped triple without resetting timestamps; appends consume literal-zero values at actual prior timestamps. Execution head 21 and rollback cursor 9 own the same logical-head invariant in their respective phases. Existing raw journal-value hint slots remain reserved and are pruned from physical frames.

## Account lifecycle and transaction-end clearing

KV namespace 22 has account-address owners and the context transaction
generation. Key 0 is created-this-transaction, key 1 destroyed, key 2 touched
for empty-account deletion, and key 3 the sticky RIPEMD160 touch. Each is the
word zero or one and starts at zero. Owned lifecycle append protocols journal
only keys 0, 1 and 2. Key 3 is never an undo target.

Finalization deletes a destroyed account, and also deletes a final empty
account when key 2 or key 3 is one. Empty means zero balance, nonce and raw
code size. CALL/STATICCALL launch and zero-value SELFDESTRUCT beneficiary
handling record the existing-empty touch cases. Positive transfers that wrap
a Word balance to zero also record a reversible empty-deletion marker, so no
global supply bound is assumed. Other message writers preserve nonzero nonce
and code until created-account destruction at finalization. Ordinary touches
roll back with their frame.

Address 3 has a historical consensus exception: its sticky touch is set
without an undo entry. It remains observable to finalization after child or
root failure. Consequently root failure cannot always select an unchanged
initial root: sticky empty-account cleanup must still be applied. The pinned
[Geth touch implementation](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/journal.go#L380-L398)
and [sticky marker](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/journal.go#L271-L286)
identify this exception. [Root admission](Concrete-root-admission.md) and
[account terminals](Concrete-trie-account-value.md) implement the initialization
and lifecycle-dependent authenticated final state. The general correctness
proof must preserve this boundary rather than assume uniform snapshot rollback.

## Private EXP arithmetic

[EXP](Concrete-exponentiation.md) owns every possible message under flags 103–106:
Ready, Saved opcode continuation, Multiply and Result. The arithmetic loop
uses no memory/frame/KV service ports. A general entry consumes its lower
stack endpoint once, and the matching resume supplies its one replacement
at the same opcode timestamp. [Ownership and rank](Concrete-exponentiation.md#definition-5-invariant-and-termination-obligation)
exclude private-message injection, competing frame control and disconnected
cursor cycles. The [maintained witness coordinator](Concrete-exponentiation.md#definition-10-maintained-arithmetic-witness-coordinator)
closes only the initialized Ready→Result subprogram; the opcode/frame
composition must still match its genuine launch and Saved/resume messages.
