# Concrete EVM circuits

The [design and roadmap](Concrete-design.md) explains the execution flow,
sharing policy, precompiles and how the component families below fit together.

The replacement accepts finite gate lists and explicit port tuples. Its local operations are Boolean AND, XOR, constants and selection. Keccak uses the backend's native permutation relation and compiled witness. SHA-256, RIPEMD-160 and BLAKE2F have explicit Rust DSL compression circuits. The Rust DSL compiles these operations to Boolean matrices and fixed permutation tuples. There is no universal opcode interpreter or whole-trie verification predicate in the component table.

The admitted message profile has initial frame gas < 2³². Gas arithmetic uses 32 bits and paid-memory extents use 21 bits, with checked carrier bounds and the frame-entry invariant described in the [efficiency review](Concrete-efficiency.md).

This is a partial implementation. The [former fixed-port model](Fixed.md) remains useful as a specification. Its earlier completion claim did not establish a runnable EVM.

## Constraint-system level

The complete resource/opcode library uses concrete PermCS components: each fixed local matrix constrains a fixed number of tagged send/receive tuples. Their payloads can depend on witness inputs. In particular, a shared opcode handler accepts a checked witness-dependent opcode byte on the execution-control channel. The physical matrix ID stays fixed, but that does not make its matched logical call labels witness-independent.

This construction uses the [PermCS port interface](../lean_model/RCSModel/AbstractPermCS.lean), beyond the RCS interface whose call set must be independent of auxiliary witness choices. The complete library is therefore not claimed to be an instance of that restricted RCS → PermCS lowering. Its pure-helper calls retain a narrower RCS-style ABI: the linker selects a constant callee ID and fixed argument/result arities. The [control description](Concrete-control.md#opcode-family) distinguishes these two interfaces. References to component IDs in the cost catalogue count physical backend matrices, including the shared PermCS handlers.

## Construction and execution

The [Lean exporter](../ZoltraakEVM/ZkEvm/Circuit/Export.lean) starts with finite bitvector expressions and uses the standard library's verified bitblaster. It emits a list of backward references. XOR and multiplexer patterns are recovered from the AIG so that the backend can use affine wiring. The [Rust compiler](../src/programs/evm/circuit.rs) validates references, resolves named pure callees, discards gates unused by ports, returned values or guards, constructs constraints and generates witness kernels. Resource components return through their explicit ports and have no ordinary returned words by default. Internal guard outputs do not enter a pure call receipt when an explicit result prefix is supplied.

The [component tool](../tools/evm-components/src/main.rs) compiles the exported library, reports actual matrix sizes, exports a backend program or executes a component's witness kernel. Execution also evaluates its local matrix equations. It does not construct an EVM execution proof.

From the repository root, run the following commands.

```sh
cd ZoltraakEVM
lake build export-evm-circuits
.lake/build/bin/export-evm-circuits .lake/evm-circuits.json
cd ..
cargo run --locked --manifest-path tools/evm-components/Cargo.toml -- \
  ZoltraakEVM/.lake/evm-circuits.json describe
```

Replace `describe` with `export /tmp/evm-program.json` to obtain the actual backend component table. `run NAME WORD...` takes decimal 64-bit input limbs, low limb first. Components with resource ports require a surrounding program to establish the permutation balance.

## What is implemented

A successful opcode component handles a case with enough remaining gas for its complete charge and with the other success conditions satisfied. A pessimistic component handles a checked exceptional case. A pessimistic component also handles the case where the current operation completes but its next byte is undefined. Successful components use the ordinary next-dispatch range. These terms describe conformations, rather than separate EVM instructions.

* [The scalar efficiency pass](Concrete-efficiency.md) replaces oversized stack arithmetic, repeated timestamp subtraction, widened comparisons and subtraction-based nonzero checks. Stack-height computations use eleven bits and gas uses thirty-two, with explicit bounds on their carriers. The admitted initial frame budget is strictly below 2³²; paid memory extents use twenty-one bits. ADD/SUB bodies use direct ripple circuits.
* [Integer kernels](Concrete-integers.md) supply shared 32-bit products, wider product coordinators and checked quotient/remainder witnesses. MUL has general and 64-bit-operand conformations and one pessimistic component. The full-width multiplication call tree remains expensive and requires efficiency review; DIV/MOD opcode components are not yet connected.
* Successful ADD, SUB, AND, OR and XOR have explicit control and stack/code ports. They check stack bounds, subtract gas immediately, check timestamps and emit the fetched byte directly as the next dispatch. Alternative conformations consume the same opcode byte; the predecessor makes no conformation guess.
* SHL, SHR and SAR have separate components for amounts below 256 and amounts at least 256. The low case checks the upper input bits and uses an eight-stage shifter. There is no 256-stage shifter.
* LT, GT, SLT, SGT, EQ, ISZERO, NOT and CLZ have successful opcode components. BYTE and SIGNEXTEND split at index 32. Their low components use five index bits, and their high components return zero or the unchanged value. Unary components use one stack interaction and one instruction interaction.
* [Copy](Concrete-copy.md) has 32 full-word alignment components, four fragment cases, maximal-batch planning, a zero-fill loop and explicit completion/resumption. It supports backward overlapping RAM and a copied source prefix followed by zero padding. Alias cases coalesce source and target visits at one timestamp. An executable coordinator collects actual witness frames and closes their permutation messages against memory/cursor boundaries. [Four copy opcode entry families](Concrete-copy-opcodes.md) authenticate stack operands and slice bounds and charge those requests; [EXTCODECOPY](Concrete-account-opcodes.md) uses the same engine after account authentication.
* Scratch RAM and stack declarations batch one through eight sorted keys per visit. An allocation anchor closes each declaration chain. Frame allocation and finalization must supply its demand token.
* A word-valued KV rollback visit reads the undo header, key and previous value and restores one entry. Completion checks that the trail reached the saved mark. Journal writes belong inside opcode components. No KV read or KV write component is registered.
* MLOAD, MSTORE and MSTORE8 have successful components with inline stack, RAM and instruction ports. Aligned word operations use one RAM interaction and unaligned word operations use two. MSTORE8 uses one RAM interaction. Growth calls an exact charge helper and binds its result to outgoing remaining gas. Growth by one word has a small dedicated helper. Arbitrary growth retains the general helper. The current memory word count is carried in hot execution control.
* Memory expansion has pure helpers for an empty range, an existing range, one-word growth, general growth and an exceptional-path charge computation. Growth computes the exact expansion cost and immediately subtracts it from remaining gas. The [resource description](Concrete-resources.md#memory-expansion) specifies the widths and arithmetic. There is no deferred allowance or gas settlement step. The general-growth multiplier is marked **probably needs improvement** in the [measured review](Concrete-efficiency.md#general-growth-row-attribution); implementation of the remaining library continues.
* Each of the nineteen implemented arithmetic opcode bytes and each of the three memory opcode bytes has one pessimistic component. It checks an actual failure or performs the operation and checks that the next byte is undefined. Memory components authenticate the stack offset before using it to justify a dynamic expansion failure. All enter one shared fault component at label 65536. Undefined bytes have no separate components. A STOP component emits a successful frame-halt tuple. End-of-code fetches produce STOP and cancel their unused memory record pair. [RETURN and REVERT](Concrete-frames.md) provide empty/within/grow/pessimistic exits without fetching a successor. [Three shared CALL-return components](Concrete-frames.md#definition-7-parent-resumption) merge successful refunds, restore failed journals and copy the requested return prefix before resuming the parent. CALL and CREATE entry/return are implemented; root initialization and finalization remain open.
* [Stack and control components](Concrete-control.md#opcode-family) share physical components across checked PUSH, DUP, SWAP and getter parameters. POP only updates height and fetches the next opcode. PUSH reads the immediate and next opcode from the same raw-code words, masks truncated input and emits STOP at EOF. Taken JUMP/JUMPI use one packed-bitmap lookup. A zero JUMPI condition does not validate the unused destination.
* [Environment components](Concrete-control.md#environment-field) read explicit cold-frame or global fields. BLOCKHASH checks its 256-block window with a full-width difference. BLOBHASH checks its index against the blob count. Invalid indices return zero. CALLDATALOAD reads a slice descriptor and one or two source words, with explicit zero padding. It can borrow suspended-parent RAM without duplicating the calldata.
* [Storage components](Concrete-storage.md) implement TLOAD/TSTORE and warm/cold SLOAD/SSTORE, including static checks, original/current/new pricing, signed frame refunds and inline undo appends. Nine coupled journal declaration components close the three journal cells at one common timestamp per index. Transaction boundaries and frame entry/return still have to establish and close these resources.
* [Account components](Concrete-account-opcodes.md) implement warm/cold BALANCE, EXTCODESIZE and EXTCODEHASH, fixed-price SELFBALANCE and warm/cold EXTCODECOPY. Account warmth uses its own namespace and inline kind-14 undo entries. An external address is truncated to 160 bits. Empty copies still pay account access and warm the address. [Account terminals](Concrete-trie-account-value.md) and [code manifests](Concrete-code-manifest.md) now provide local declarations; full selected-key coverage and authenticated root linkage remain required.
* [LOG0–4](Concrete-log-opcodes.md) share four family bodies. They charge topic/byte gas and memory immediately, snapshot bytes through the copy engine into a fresh RAM owner, and journal a namespace-17 log count. Six coupled metadata cells per index can be reused after rollback. Only the final committed prefix belongs in public output; allocation and final-output boundaries remain open.
* [CALL preparation](Concrete-calls.md) authenticates operands/context, charges combined memory growth, caches the successor and reserves the result slot. [Account/code resolution](Concrete-call-resolution.md) charges original/delegated access and value costs before the child checkpoint. [Launch and completion](Concrete-calls.md) implement depth/balance checks, gas forwarding, context initialization and inline transfer undo. Empty-code calls complete without a child allocation. Rare touch conformations cover zero-value empty accounts and modulo-wrap transfers without imposing a supply bound.
* [SELFDESTRUCT](Concrete-selfdestruct.md) coalesces self-beneficiary visits, transfers balances with modulo-256 arithmetic, and records created-account destruction. Separate rare touch cases handle zero-value and positive-wrap empty recipients. Nonce/code remain until transaction finalization; ordinary and sticky deletion markers retain their distinct rollback behavior.
* RLP header parsing has seven finite prefix classes, with byte bounds, canonical length checks and a 532-byte node bound. Trie walking and writeback remain to be connected.
* The [node hash service](Concrete-node-hash.md) allocates a globally fresh immutable buffer, streams full blocks and validates its final EVM digest through actual calls to Keccak. Node declarations handle up to eight keys per visit with five-bit indices. [Trie node parsing](Concrete-trie-nodes.md) checks empty/branch/path shapes, caches decoded references in one typed readonly history per field, and exposes bounded leaf-value views. Inline nodes use literal bytes with a fresh view ID. [Sparse paired traversal](Concrete-trie-work.md) now includes shared/distinct/mixed branches, maximal path jumps, unchanged frontiers and storage terminals. [Account terminals](Concrete-trie-account-value.md) bind actual field/lifecycle histories and code manifests. The [storage coordinator](Concrete-trie-storage-traversal.md) closes its recursive commit/discard work. Account routing and root admission/binding remain unfinished.
* [KECCAK256](Concrete-keccak-opcode.md) authenticates its stack range, charges gas and immediate memory expansion, and resumes after a shared [byte-slice hash job](Concrete-keccak-slices.md). Forty service components provide fixed-byte full-block wiring and specialized final boundaries for RAM, calldata and raw code. The executable hash coordinator validates actual component/native frames and closes their complete memory/permutation boundary. Keccak-f remains distinguished.
* [Code loading](Concrete-code-loading.md) allocates fresh immutable code handles, constructs the jump-destination bitmap with a PUSH countdown carried across words, and derives delegation properties. Existing code preimages are declared directly; initcode snapshots use the shared RAM copy engine. Hashed jobs return a real digest for their client to bind to authenticated account state or the creation request. CREATE's scan-only snapshot omits hashing and returns a separate record with no digest; CREATE2 retains the hashed path.
* [CREATE/CREATE2 preparation](Concrete-creation.md) has four pooled argument/charge/result-reservation conformations. [Creator admission](Concrete-creation-entry.md) checks depth, balance and nonce and journals the nonce increment before the child checkpoint. Two [address components](Concrete-creation-address.md) construct canonical short RLP or the fixed CREATE2 preimage and invoke the distinguished Keccak boundary. Four [snapshot/address clients](Concrete-creation-code.md) link admission to the real code catalogue and computed target address. [Target initialization and launch](Concrete-creation-launch.md) warm the destination before the child mark, journal account/value changes after it and initialize an isolated constructor frame. [Constructor return](Concrete-creation-return.md) rolls back failures, charges code deposit immediately and installs actually hashed runtime code. Empty initcode completes without a child allocation.
* The [identity precompile child driver](Concrete-identity.md) authenticates the input descriptor, charges its native price and snapshots output through the shared copy engine before emitting the ordinary frame halt. Empty and out-of-gas paths avoid copying. Root native input/output adaptation remains separate.
* Keccak has one full 136-byte rate-block component, one final component for all 136 tail lengths and the existing native Keccak-f component. Finalization returns only the four digest lanes. The standalone full-block wrapper uses separate request/reply flags 64/65. CALL owns flags 30/31; different tuple lengths would not separate those protocols because the permutation bus pads them with zeros. The wrapper's ordinary call ABI would unnecessarily double the rounded global bus width. Inputs use little-endian Keccak lanes. The memory loader must convert EVM byte order by static wiring.
* [SHA-256 and RIPEMD-160 child drivers](Concrete-hash-precompiles.md) authenticate their suspended-parent input, deduct native gas immediately, stream 64-byte blocks through shared fixed-alignment loaders, construct real padding and return a stable 32-byte RAM output. Pure compression calls bind every intermediate state. [RIPEMD compression](Concrete-ripemd160-compression.md) implements both 80-step lines and feed-forward with 32-bit arithmetic. [Root admission](Concrete-root-hash-precompiles.md) reuses the same streaming stages with full-length price classification.
* [BLAKE2F](Concrete-blake2f.md) parses its 213-byte input at one of 32 fixed alignments, charges the supplied 32-bit round count, executes ten fixed schedule phases in a counted loop and writes the exact 64-byte result. The same loader accepts RAM or immutable root input with checked 64-bit offsets. Invalid length, flag and gas share compact exceptional paths; zero rounds is valid. Root admission/output authentication remains separate.
* SHA-256 compression includes the 64-round schedule and feed-forward in one bounded circuit. Its additions materialize 32-bit results and use sparse carry equations. It takes twelve packed scalar words and returns four; the streaming driver supplies padding, gas and resource ports.

The [measured cost table](Concrete-costs.csv) reports witness words, Boolean rows, Boolean matrix terms including constants, native rows, port counts and the longest tuple for each component. Matrix terms matter as well as row count. Inlining affine addition results throughout SHA-256 made those forms dense. Materializing the results retains sparse equations. A native Keccak row count of zero means its separate native relation performs the permutation. It does not mean the permutation is free. The eight-key scratch declaration component still spends constraints on key order, limits and closing timestamps. The specialized node declaration uses the fixed node bound and the maximal closing timestamp to avoid that general bookkeeping.

The current catalogue has 862 component IDs: 839 exported Lean components and 23 Rust DSL/backend components. Summing each physical definition once gives 1,014,048 Boolean rows and 6,200,265 matrix terms, including constants. Keccak-f uses its separate native relation. These are catalogue totals; an execution instead costs the sum of each component's row count multiplied by its visit count.

The catalogue has concrete bodies for 142 of the profile's 149 opcode bytes. CALL and CREATE use the connected stages listed below. This includes standalone helpers as well as components that inline the same functions. It is a library for implementation review, rather than a prediction of the deployed table after entry-point linking and removal of unused helpers.

| Component class | IDs | Current coverage |
|---|---:|---|
| Standalone word and copy helpers | 53 | Arithmetic, comparisons, shifts, word windows and byte tail |
| Successful opcode components | 99 | Arithmetic, memory/copy/hash, storage/account, logs, terminal and destruction bodies |
| Pessimistic opcode components | 50 | One component per opcode or checked opcode family |
| Shared fault component | 1 | Empty return data and zero remaining gas |
| Copy components | 47 | Thirty-two full-word alignments, fragment/zero-fill components, planning and completion |
| Scratch declarations | 27 | RAM, stack and cold-frame anchors and batches |
| CALL-return protocol | 3 | Success, rollback start, rollback completion and shared-copy resumption |
| CALL preparation | 6 | Two argument-count families, within/grow/pessimistic |
| CALL account/code resolution | 2 | Original account and one delegated lookup |
| CALL launch/completion | 10 | Abort, soft failure, entered/empty plain/transfer and rare deletion-touch cases |
| KECCAK256 resumption | 1 | Digest replaces its reserved zero stack word |
| Byte-slice hash components | 40 | Two begin cases, thirty-two full alignments, six final cases |
| Code loading and declarations | 14 | Fresh handles, direct/snapshot scanners, empty anchor, hash-bound immutable manifests, joins and scan-only snapshots |
| CREATE/CREATE2 preparation | 4 | Pooled within/grow/empty/pessimistic argument and charge stages |
| Creation address derivation | 2 | Canonical RLP creator/nonce and fixed salt/initcode-digest preimages |
| Creator precheck and nonce admission | 3 | Source abort, pooled depth/balance/nonce failure, and journaled nonce increment |
| Creation snapshot/address clients | 4 | Load start, CREATE/CREATE2 joins and computed-address completion |
| Creation target initialization and launch | 5 | Collision, empty/entered plain/transfer, inline warmth and undo |
| Constructor return and deployment | 6 | Failure/rejection, rollback join, empty success, code loading and journaled installation |
| Identity precompile child driver | 4 | Empty/copy/out-of-gas entries and shared-copy completion |
| SHA-256/RIPEMD-160 streaming drivers | 46 | Four entries, three request stages, thirty-two full-block alignments, three padding cases, two compression joins and two finalizers |
| BLAKE2F driver and round loop | 45 | Thirty-two input alignments, two failure bodies, ten fixed schedule phases and finalization |
| Root SHA-256/RIPEMD-160 admission | 4 | Immutable-input normal/out-of-gas wrappers with full-length pricing |
| Root result and identity | 3 | Owned root-frame halt adapter and immutable-view identity normal/out-of-gas |
| Root journal settlement | 3 | Success/refund completion and shared REVERT/fault rollback-to-zero with saved-result join |
| Root constructor completion | 5 | Direct authorized result, exact rejection/deposit and actual snapshot/hash installation |
| Root message/environment setup and initial code barrier | 5 | Owned authorization, fresh resources, environment histories and serialized code request/join/release |
| Public paired account roots | 2 | Public root claim to exact role-1 traversal, with empty/nonempty private address selection |
| Root CALL effects and frame launch | 12 | Original/delegated resolution, clean value/touch journal prefix, CALL/CREATE cold initialization and empty/native/code launch |
| Root CREATE entry | 9 | Prelude nonce/address, collision/birth, one initcode copy and scan-only completion |
| Public output and committed events | 7 | Actual settled output/source-qualified hashing, exact committed metadata prefix and independently fixed summary/event claims |
| Log metadata declarations | 9 | Six coupled staging cells per event; sorted declaration batches |
| Journal declarations | 9 | Coupled three-cell anchors and batches |
| Storage pricing | 1 | Exact original/current/new gas and signed refund delta |
| Rollback components | 2 | Word restoration and completion |
| RLP headers | 7 | Canonical prefix classes |
| Node allocation, declaration and hashing | 17 | One allocation component using the shared fresh-owner channel, nine declaration components, seven hash components |
| Trie compact-path and integer codecs | 6 | Canonical bounded encoders and decoders |
| Trie account-value codecs | 2 | Canonical nonce/balance/storage-root/code-hash payloads |
| Trie secure-key hashes | 2 | Fixed 20-byte address and 32-byte slot preimages; one native permutation each |
| Trie child-reference decoder | 1 | Empty/hash/inline outer forms; recursive node validity remains separate |
| Authenticated node outer headers | 4 | Empty trie, short list and two bounded long-list forms |
| Inline node opening | 1 | Literal bytes and a fresh view ID; no RAM materialization |
| Branch-node parsing | 36 | Begin, thirty-two buffer alignments, one literal body and two finish bodies |
| Path-node parsing | 45 | Empty summary, six compact-path stages, thirty-three extension bodies and five leaf-value bodies |
| Byte-backed leaf decoding | 65 | Thirty-two storage alignments, thirty-two account alignments and literal storage; direct/lazy source selection in the same bodies |
| Shared trie opening and sparse branch traversal | 8 | One shared hash/inline opening, branch begin, four child positions and finish |
| Individual trie openings and exhausted extensions | 7 | Four side/source openings and three direct child-reference normalization cases |
| Distinct trie branch traversal | 7 | Begin, unchanged-digit skip, four selected-child positions and finish |
| Maximal trie path jumps | 64 | One work-to-work body for each fixed nibble count 1…64 |
| Basic unchanged trie frontiers | 5 | Zero-key empty/reference/shared-view identity cases; zero Boolean rows |
| Mixed branch/path traversal | 8 | Sixteen-digit projection of one actual branch and virtual path heads; positive or unchanged child work |
| Committed storage terminals | 5 | Raw secure-slot hash, lazy decoded values and actual current/original KV endpoint binding |
| Discarded-account storage terminals | 2 | Initial storage authentication and final KV closure under an owned account-absence capability |
| Account trie terminals | 5 | Owned account/lifecycle histories, code manifests and surviving/discarded storage delegation |
| Distinct leaf frontier comparison | 1 | Equal decoded values through matched ports, with separately authenticated original metadata |
| Extension frontier comparison | 4 | Shared/distinct parent references and actual branch-child lookahead |
| Immediate memory charge helpers | 5 | Empty, existing range, one-word/general growth and exceptional quote |
| Frame gas admission | 1 | Initial frame gas strictly below 2³² |
| Integer kernels | 6 | Shared products and checked quotient/remainder; complete call-tree costs are reported separately |
| SHA-256 compression | 1 | Compression kernel |
| RIPEMD-160 compression | 1 | Two fixed 80-step lines and feed-forward |
| Keccak wrappers and permutation | 3 | Full block, final block and native permutation |

The longest tuple is 52 words, so the rounded word axis is 64. Eight node declarations use 923 Boolean rows. A full node hash visit uses 941 rows plus its Keccak call, and a final visit uses 1,822 rows plus its final-block callee. Trie address/slot hashing adds 32/0 Boolean rows plus one native permutation. A child-reference decode uses 737 rows; outer-header components use 137–203 rows. SHA-256 compression uses 26,880 rows and 279,191 Boolean terms; RIPEMD-160 uses 23,904 rows and 226,282 terms. BLAKE2F uses 3,170 rows per counted round, with 1,075/1,198-row input loading and 194-row finalization. One-word memory growth uses 476 Boolean rows, compared with 3,121 for the general growth helper. Aligned MLOAD within existing memory uses 1,304 rows. STOP and the shared fault emitter have no Boolean rows. These are compiled circuit costs, without workload frequency estimates. Frame-return caller rows, per-entry rollback visits and per-word output-copy visits are separate costs.

## Proof boundary

[The local gate relation](../ZoltraakEVM/ZkEvm/Circuit/Relation.lean) has one witness bit per AIG node and one Boolean equation per node. Lean proves that this relation accepts exactly the result of the bitvector expression. [Primitive proofs](../ZoltraakEVM/ZkEvm/Circuit/Primitives.lean) identify arithmetic with the corresponding opcode function, source windows with shifted words, masked writes with their word formula and immediate affordable gas subtraction with natural subtraction and a zero borrow bit.

The full export and import pipeline is executable. A kernel proof connecting the serialized optimized netlist and Rust matrix compiler to this local relation remains open. The XOR and multiplexer identities are proved locally. The exporter, optimizer and port encoder still need their combined refinement theorem.

Further proof integration, including baseline Boolean circuit proofs, is deferred until the component library and its costs have been reviewed. New components are concrete implementations for that review. They do not establish full EVM equivalence yet.

## Remaining implementation

Heavy ordinary integer operations, including unsigned DIV/MOD, remain in scope but are deferred pending backend/cost review. Copy, storage and frame/resource implementation continues first.

1. Complete successful and pessimistic conformations for the [remaining seven opcode bytes](Concrete-control.md#remaining-opcode-bodies). Retain the shared fault component and the preceding-opcode check for an undefined next byte. Undefined bytes get no individual component bodies.
2. Supply the remaining opcode and frame components, including numeric operations with appropriate word implementations. Inline journal operations and accesses in these components.
3. Reuse the connected copy engine in further byte-range services. Copy opcode entries and CALL-return consumers authenticate their arguments and bind the saved execution continuation. Source padding and memory-backed tails use the shared engine.
4. Complete resource closure between the [sparse paired trie call tree](Concrete-trie.md#definition-4-work-cases-and-calls) and its public roots. The [implemented traversal stages](Concrete-trie-work.md) cover shared/individual openings, shared/distinct/mixed branches, maximal fixed-count jumps and unchanged-frontier comparisons. Mixed branch/path splitting, distinct leaf comparison, extension-frontier lookahead and [storage terminal binding](Concrete-trie-storage-value.md) have concrete bodies. [Account terminals](Concrete-trie-account-value.md) use the [lazy decoded histories](Concrete-trie-leaves.md) to bind account/lifecycle endpoints and code manifests. The [account coordinator](Concrete-trie-account-traversal.md) closes account routing and delegates exact nested work to the [storage coordinator](Concrete-trie-storage-traversal.md), including commit/discard closure. The [public root gate](Concrete-root-state.md) binds exact root claims to account work; enclosing execution/resource closure remains. Recursive work carries bounded context; the node parser has a separate local cursor.
5. Link the implemented native root wrappers and root-result transport to authenticated root admission/finalization. All four precompiles without bigint multiplication (SHA-256, RIPEMD-160, identity and BLAKE2F) have child bodies and root input/output transport. Root identity returns its immutable input view, so it supports gas-affordable sizes beyond the child RAM domain. Account/input authentication and complete resource closure remain separate; implemented [public output binding](Concrete-root-public.md) hashes actual root output. Precompiles involving bigint multiplication stay excluded.
6. Link admission-boundary inputs, code authentication, resource demands, execution endpoints and output claims to the concrete table. After efficiency review, supply the refinement witness from the semantic model and prove the resulting acceptance statement.

Transaction admission, fee settlement and independent Jaune equivalence retain their earlier scope. The component-library goal concerns executable message execution and its resources. The memory components bind the exact expansion charge and supply their exceptional paths. Context and history readers require the entry/frame producers to bind their initial fields and slices. Nested CALL and CREATE entry/return are implemented. [Root setup](Concrete-root-admission.md) initializes resources/environment and completes initial code loading before entry resolution. [Root CALL entry](Concrete-root-call-entry.md) and [root CREATE entry](Concrete-root-creation-entry.md) perform message effects, initialize cold fields and launch actual execution. [Root constructor completion](Concrete-root-creation-return.md) checks deployment and emits its result directly; [root journal settlement](Concrete-root-settlement.md) runs failure rollback and transports actual success refunds. [Public output/log binding](Concrete-root-public.md) consumes the genuine settled result and committed count; [public paired roots](Concrete-root-state.md) feed account traversal. Complete execution/resource composition and input/environment/warmth/transient/history authentication remain open.
