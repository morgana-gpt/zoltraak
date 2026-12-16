# Shared byte-range copy implementation

This is a resource-level copy engine in the [concrete catalogue](Concrete.md). Its components are finite Boolean circuits with memory-history ports. They copy bytes and advance resource timestamps. EVM opcode entry components separately authenticate stack arguments and slice descriptors, charge gas and memory expansion, choose a safe direction and bind the engine's result to execution control. The [copy opcode components](Concrete-copy-opcodes.md) provide that entry layer for MCOPY, CODECOPY, CALLDATACOPY and RETURNDATACOPY.

## Memory byte and valid source prefix

A [memory-history value](Concrete-resources.md#memory-history) contains 32 bytes in EVM big-endian byte order. Its four 64-bit limbs are passed low limb first. A memory byte address a selects word floor(a/32) and byte a mod 32 within that word.

A copy request specifies a source namespace/owner/address, a target RAM owner/address, a byte count L and a valid source-prefix length V, with 0 ≤ V ≤ L. For 0 ≤ i < V, target byte D+i receives the source byte S+i. For V ≤ i < L, it receives zero. Other target bytes keep their previous values. Source namespaces are RAM 0, immutable input 2 and raw code 5. The target namespace is RAM 0.

The target address, L and V use checked 26-bit carriers. A nonempty target range satisfies D+L < 2²⁶. A valid source prefix satisfies S+V < 2⁶⁴. Source addresses can therefore cover long immutable buffers. Target word indices use 21 bits. Byte offsets use five bits; one-word fragment counts use six bits and are checked at most 32. Owners, tickets and clocks retain 64-bit carriers. Full-word source indices use 59 checked bits, as source addresses are 64-bit byte addresses.

Snapshot-copy semantics also require a safe direction. If the source and target are the same RAM owner and S < D < S+V, a backward copy is required. The backward engine requires V=L. Padded immutable slices belong to separate resources; a padded overlapping live source requires a separate immutable buffer. Forward copies are safe in the remaining cases. MCOPY entry must derive this direction from its authenticated arguments. Calldata/code/returndata entry must bind V and the physical source address to the authenticated slice.

## Byte-range cursor

channel flag 17 carries (run, whole-copy ticket, clock, source namespace, source owner, source byte address, target owner, target byte address, remaining bytes, valid source bytes, direction). Direction zero means forward and one means backward. In the forward case, the source address advances only by consumed valid bytes; it stops at the source endpoint while zero padding continues. In the backward case the base addresses stay fixed and the remaining prefix shrinks.

The whole-copy ticket precedes the initial clock. An EVM entry can use its opcode clock as the ticket and begin resource copying at clock+1. Every subjob uses its own starting clock as its ticket. These subjob tickets differ from the whole-copy ticket, so finishing a word batch cannot resume the EVM opcode prematurely.

## Planning command

The [planner](../ZoltraakEVM/ZkEvm/Circuit/CopySlices.lean) consumes one byte-range cursor and emits a subjob plus a saved continuation. Full-word batches are maximal. The mutually exclusive planning cases are:

| Component | Condition and work |
|---|---|
| `copy_slice_bulk_forward` | Aligned target with at least 32 remaining valid bytes; copy floor(min(remaining,valid)/32) words. |
| `copy_slice_bulk_backward` | Aligned target endpoint with at least 32 remaining bytes, all valid; copy floor(remaining/32) words from high addresses down. |
| `copy_slice_fragment_forward` | Leading/trailing partial target word, or a valid-source prefix ending within one word; consume up to the target-word boundary. |
| `copy_slice_fragment_backward` | Trailing or leading partial target word; consume the highest remaining bytes. |
| `copy_slice_zero_bulk_forward` | Aligned target with no valid bytes and at least 32 remaining bytes; zero floor(remaining/32) words. |

channel flag 18 saves (run, subjob ticket, whole-copy ticket, source namespace, source owner, next source address, target owner, next target address, remaining bytes, valid bytes, direction). It omits the clock, which completion supplies. `copy_slice_next` joins this record with completion channel flag 6 and requires completion clock > subjob ticket. It then emits the next cursor. `copy_slice_done` requires both remaining counts zero and emits completion for the whole-copy ticket.

The planner verifies the complete source and target ranges before narrowing arithmetic. Its metadata steps perform no memory access and do not advance the clock. Every target-word visit advances the clock once.

## Full-word command

Channel flag 3 carries the eight-word tuple
`[3, run, clock, sourceOwner, sourceWordIndex, targetOwner, packed, subjobTicket]`.
There are 32 `copy_full_a` components, one for each fixed source byte offset a.
An aligned visit reads one source word. An unaligned visit reads two. The target
is a complete word.

`packed` combines the following fields; its upper thirteen bits are zero.

| Bits, low endpoint inclusive | Field | Value width |
|---|---|---:|
| 0–2 | Source namespace | 3 |
| 3–7 | Source byte offset | 5 |
| 8–28 | Target word index | 21 |
| 29–49 | Remaining word count | 21 |
| 50 | Backward direction | 1 |

The other cursor fields keep 64-bit carriers. In particular, source byte
addresses remain 64 bits and source word indices retain all 59 meaningful
bits; source/target owners, run, clock and subjob ticket are not narrowed.
The [coordinator codec](../src/programs/evm/copy.rs) reconstructs these logical
fields before supplying the unchanged kernel argument layouts.

The planner checks targetAddress + remainingBytes < 2²⁶ before forming a
bulk cursor, so its target word index and floor(remainingBytes/32) fit 21 bits.
Forward planning takes the smaller remaining/valid prefix; backward planning
requires the entire prefix valid and starts at the checked high endpoint.
The full-word body checks its incoming index/count carriers and uses 21-bit
index steps and count subtraction. Its wrap checks remain required whenever
another full word follows; any unused final index still has its encoded
21-bit value. `copy_done` requires the complete remaining-count carrier zero.
Zero-fill jobs use channel 20, fragments use 19 and saved byte cursors use
17/18: packing flag 3 changes none of those tail or resumption protocols.

The [word loop](../ZoltraakEVM/ZkEvm/Circuit/Copy.lean) detects whether either source read is the target RAM word. That source record then carries the write, avoiding a second active visit to the same key at the same timestamp. An inactive separate-target record cancels an identical pair. Only its outgoing timestamp and value are selected; the entire tuple is not masked. `copy_done` consumes a zero-word cursor and completes the subjob.

The aligned visit uses 984 Boolean rows, down from 2,043. An unaligned visit uses 1,681, down from 2,813. Fixed alignment is wiring rather than a variable source shifter. Source indices use 59 checked bits; target indices and word counts use 21. A shared prefix circuit increments or decrements each index without constructing a full-width signed delta. Index wrap is rejected whenever another word remains; unused indices after the final word need not fit the following request.

Packing adds no component ID or visit. Full-word loop rows, matrix terms and
witness words are unchanged. The backward bulk planner drops from 532 to
531 rows, 2,088 to 2,077 terms and 16 to 15 witness words because the packed
target index no longer needs unused high subtraction bits. It reduces an aligned full-word visit from 60 to 52 unpadded
tuple words across sends and receives, and an unaligned visit from 78 to 70.
Each bulk planner transfers 32 instead of 36 words; `copy_done` transfers
12 instead of 16. A bulk subjob with W full-word visits therefore saves
8W + 8 tuple words including its planner and completion. All 67 leading
flag-3 ports in the copy family use the same eight-word representation;
there are no conditional leading flag-3 alternatives in that family.

## Fragment command

channel flag 19 carries (run, subjob ticket, clock, source namespace, source owner, source word index, source byte offset, target owner, target word index, target byte offset, count, valid count). It requires 1 ≤ count ≤ 32−target offset and 0 ≤ valid count ≤ count. At most two source words are needed. The second is active exactly when source offset + valid count > 32. Padded requested bytes do not cause nonexistent source accesses.

The four physical cases are:

| Component | Old target value and active memory records | Boolean rows |
|---|---|---:|
| `copy_fragment_zero` | No valid source bytes; target RAM only. | 1,036 |
| `copy_fragment_separate` | Nonempty source prefix with no target alias; source word(s) and target. | 4,707 |
| `copy_fragment_first` | Target equals first source RAM word; first source record carries the write. | 4,510 |
| `copy_fragment_second` | Target equals active second source RAM word; second source record carries the write. | 4,445 |

These cases preserve one timestamp per visit and one active record per key. All source and target timestamps are checked against the current clock. A variable source window uses one 512-bit funnel shift; prefix masks and target positioning replace exactly the requested target bytes. The separate pure `copy_tail` helper returns only the four result limbs, with its guards internal to the circuit. It uses 3,746 rows, down from 5,130. The shared funnel applies its five
fixed shift stages from 128 down to 8 bits before selecting the upper half.
A complete variable window then needs 1,488 mux rows instead of 2,064 for
the standard low-to-high order: each fragment case above saves another
576 rows and 4,032 terms without adding ports, components or visits.

The variable-offset fragment cost remains a review item. It is paid at boundaries, not for every full word. No baseline Boolean-circuit refinement proof is added here.

## Zero-word command

channel flag 20 carries (run, subjob ticket, clock, target owner, target word index, remaining word count). `copy_zero_full` consumes the actual previous target record, writes a zero word and advances the word index and clock. It uses 297 Boolean rows and one RAM interaction. `copy_zero_done` consumes the zero count and completes the subjob. It requires no source declaration or zero-valued service RAMlet.

## EVM continuation

channel flag 7 carries (run, whole-copy ticket, next dispatch, frame, code, PC, remaining gas, stack height, code size, paid memory extent). `copy_resume` joins it with whole-copy completion and emits [execution control](Concrete-resources.md#execution-control) at the returned clock. This join has no Boolean rows. Entry must bind every saved field, including the exact immediate memory/copy charge and the predecessor's checked next dispatch. A pessimistic entry can save shared-fault dispatch and zero gas, while still completing any performed copy.

The engine reserves the full control families 3, 6, 7 and 17–20, including every ticket and payload its components can emit. Composition must prevent other implementations from forging those messages. Memory-history interactions remain in namespace-qualified channel flag 1 records. This is a protocol/ownership obligation, not an extra runtime permission primitive.

## Execution size and theorem to prove

For L>0 let W = ceil(((D mod 32)+L)/32), and put W=0 for L=0. The engine writes each intersected target word once, so completion clock = initial clock + W. Forward planning uses at most three fragments, two full-word batches and five subjobs in total. Backward planning uses at most two fragments, one batch and three subjobs. Bulk loops need one component per word, without a planner visit per word.

Including dispatch, subjob completion, cursor joins and final completion, the forward bound is W+13 component visits; a nonpadded forward or backward copy needs at most W+8. EVM resumption adds one visit. These bounds exclude source/target declarations, authentication and opcode entry.

The refinement theorem to prove is: for a well-formed request with a safe direction, owned control families and supplied memory-history boundaries, an accepted complete copy trace is equivalent to the snapshot byte update defined above, preserves every other memory value, and satisfies the clock and visit bounds. The current kernels and coordinator provide the implementation to review for that statement; its Lean refinement and ownership proofs remain deferred. EVM initialization and authenticated buffer declarations remain required integration obligations.

## Executable witness coordinator

The [copy coordinator](../src/programs/evm/copy.rs) selects legal cases, supplies current memory words/timestamps and executes the generated kernels. The kernels compute values and outgoing cursors; the coordinator does not replace copying with a reference semantic predicate. It collects actual witness frames, validates their local matrices, applies the emitted memory records and verifies exact permutation balance against the initial cursor, completion and initial/final memory records. Those memory records are boundary assumptions/claims that the EVM caller must bind.

The component tool accepts `copy JOB.json`. The JSON object supplies `run`, `token`, `clock`, `source_namespace`, `source_owner`, `source_address`, `target_owner`, `target_address`, `byte_count`, `valid_bytes` and `memory`. Each supplied memory word has `namespace`, `owner`, `index`, `timestamp` and four low-first `value` limbs. Absent RAM words start at zero; immutable source words must be supplied. The coordinator derives backward direction for right-overlapping RAM and rejects a padded right-overlapping live source. Its report includes component visit counts, final clock and the touched initial/final memory boundaries. Frames are also returned through the Rust API, ready for the backend's frame packing.

For focused review, the Lean exporter accepts `OUT.json copy` for the 48 copy definitions (47 resource components plus the pure tail), or `OUT.json copy-slices` for the fourteen new components. `ports NAME WORD...` executes a kernel and prints its actual emitted/consumed tuples. These modes leave the normal full-catalogue export available.
