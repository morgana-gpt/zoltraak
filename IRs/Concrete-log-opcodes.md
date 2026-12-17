# Log commands and private payload snapshots

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

A log command records the current context address, zero to four 256-bit topics, and a byte snapshot of the current frame's RAM. LOG0 through LOG4 share four finite PermCS component bodies. They use [execution control](Concrete-resources.md#execution-control), inline resource-history ports, and the existing [copy engine](Concrete-copy-opcodes.md#copy-handoff-and-completion). No resource read/write service component is added.

## Log command

Let k be the topic count, with 0 ≤ k ≤ 4. The opcode is 0xa0 + k. It pops offset d, byte length l, and then topics T₀ through Tₖ₋₁ in stack order. A completed command reduces stack height by 2 + k. Its address is the 160-bit current context address, including the inherited context address under DELEGATECALL.

Cold-frame field 0x102 supplies that address in bits 0–159, the transaction generation in bits 160–223, the static-context bit in bit 224, and zeros in bits 225–255. LOG is forbidden when the static bit is one. Successful components authenticate this context; a pessimistic component authenticates it whenever static prohibition can justify the exceptional transition.

Let w be paid memory extent in words and C(w) = 3w + floor(w²/512). The opcode price is p = 375·(k + 1) + 8l. For l > 0 let n = ceil((d + l)/32), and let w′ = max(w,n). Remaining gas becomes g′ = g − p − C(w′) + C(w). All charges are immediate. For l = 0, w′ = w and d is unused.

The admitted frame profile has initial gas < 2³², current gas fitting 32 bits, paid memory fitting 21 bits, and C(w) + g ≤ initial gas. Affordable nonempty offsets and lengths fit 26 bits; successful nonempty components check the original 256-bit operands' discarded bits. Source RAM must satisfy the frame's existing zero-initialization and paid-memory invariants. A general-growth component binds the actual gas and extent from `memory_grow` through a pure-call receipt.

## Payload owner

A nonempty completed log snapshots the l bytes beginning at d in the current frame's RAM. Its target is a fresh RAM owner P, at byte zero, with a declaration demand for ceil(l/32) words. Copying uses memory namespace 0 for both owners. P must differ from the current frame, so the copy always runs forward and cannot alias the source.

channel flag 27 carries the single allocator token [27, nextOwner]. Owner zero is reserved. A normal nonempty component receives this token and sends [27, nextOwner + 1], checking nonzero ownership, absence of wraparound and disjointness from the source frame. Entry must establish the stronger global invariant: nextOwner has never been allocated, all allocated frame and payload owners are below it, and every producer uses this same allocator. Allocation is not rolled back. These are resource ownership conditions, not a separate runtime permissions primitive.

The component emits the existing RAM demand [5, 0, run, P, ceil(l/32), 2⁶⁴ − 1]. The final field is a bound on the last resource clock. The declaration loop must close every accessed RAM history against the actual final values; the fresh target starts with zero words. After snapshot completion, the payload owner remains private and immutable. Future frame allocation must never reuse it.

An ordinary empty log uses payload owner zero, has no payload RAM demand, does not receive the allocator token, ignores the offset, and does not invoke the copy engine.

## Committed log count

The committed-prefix length c is a KV value in namespace 17. Its owner limbs are [run, 0, 0], its generation is zero, and its key is the 256-bit word zero. Its value is [c, 0, 0, 0], with c fitting 32 bits. A completed LOG changes c to c + 1 and checks that this increment does not overflow.

The transaction producer initializes c to zero and maintains its 32-bit bound. Under the global gas budget, the stronger invariant 375c ≤ charged log gas bounds reachable counts far below overflow. The local circuit's counter overflow check is a resource-domain condition; it does not introduce a new EVM exceptional case.

Each increment appends an undo entry of kind 17 through the existing three-cell journal and channel flag 21 head. Its owner is [run, 0, 0], generation zero, key zero and previous value [c, 0, 0, 0]. The undo header is run + 17·2¹⁶⁰. Header, key and previous value occupy namespaces 8, 9 and 10 at one trail index. All three old values are authenticated, including on reuse after rollback, and the common timestamp advances to the opcode clock.

Rollback kind 17 restores c. It does not delete payload RAM or erase staged metadata. Reusing the restored index overwrites every metadata cell from its authenticated current contents. Rollback must admit 17 explicitly while continuing to exclude immutable original-storage namespace 15. The same frame mark that protects storage also protects the committed log prefix; no change to the saved return-continuation layout is needed.

## Staged log metadata

Metadata uses memory namespace 21, owner run. Log index c has exactly six 256-bit cells, at keys 6c + r for 0 ≤ r < 6.

| Cell r | Value |
|---:|---|
| 0 | The 160-bit context address, zero-extended to 256 bits |
| 1 | Four 64-bit limbs: payload owner P, byte length l, topic count k, zero |
| 2–5 | T₀ through T₃, with every unused topic word set to zero |

Every completed LOG writes all six cells at one clock. Their prior timestamps are represented by one common timestamp, and every prior value is authenticated. Their shared initialization and coupled writers establish that common-timestamp invariant. Generic scratch declarations for namespace 21 close the initial-zero and actual-final histories. Metadata index arithmetic uses 35 bits for 6c + r, retaining all bits of a 32-bit count.

Metadata is staging, not public output. The final output binder must expose exactly indices 0 through final committed count − 1, their recorded topics, and exactly the declared number of payload bytes. It must bind the committed count to the final namespace 17 record. Metadata and payloads belonging to reverted indices remain private, even though their resource declarations still close. The [public-output family](Concrete-root-public.md) implements that binding separately from the LOG components.

## Copy handoff

For a nonempty command, the component authenticates the operands and writes the event records at clock t. It sends channel flag 17 with source namespace 0, source owner equal to the current frame, source offset d, target owner P, target offset zero, remaining bytes l, valid bytes l and forward direction. The whole-copy ticket is t and the first engine clock is t + 1.

channel flag 7 saves the post-opcode execution control. `copy_resume` can restore that control only after the whole-copy completion token. Holding the source frame's execution control until completion ensures that later opcodes cannot change the source bytes during the snapshot. A completed empty log returns directly to execution control.

## Pessimistic transition

One pessimistic body handles all five log opcodes. It admits actual stack, static-context, gas or memory failure, or a completed command followed by an undefined instruction byte. It authenticates length before using it to justify an operand-dependent gas or memory failure, and offset before an expansion failure. `memory_quote` receives zero rather than underflowed or inactive chargeable gas, and its actual receipt binds the resulting failure bit, gas and extent.

On an actual failure, the count, metadata and journal remain unchanged; the old PC, height and paid memory are retained, with zero gas and shared fault dispatch 65536. A completed-prefix undefined-next transition first retains its event, count increment, undo entry and actual copied bytes, then faults. Frame rollback subsequently restores the committed count.

To retain one fixed port shape, the pessimistic body always reserves one fresh payload owner. An actual failure or completed empty command therefore reserves one private orphan owner, emits a zero-word RAM demand and launches an empty copy cursor before the fault continuation. Such a reservation has no committed-log effect and is never reused. This is a bounded rare-path resource cost. The ordinary successful empty body has no such reservation.

## Physical components and measured costs

The opcode byte 0xa0 + k supplies k. Each body derives its canonical receive byte from k and checks k ≤ 4. Permutation matching binds that choice to the actual LOG byte. All four physical conformations consume the same LOG0–LOG4 byte family; no conformation byte is carried.

| Conformation | Shared body | Boolean rows |
|---:|---|---:|
| 1 | Nonempty, already within paid memory | 4,037 |
| 2 | Nonempty, general memory growth | 4,013 |
| 3 | Empty, no allocation or copy | 3,054 |
| 0 | Pessimistic family | 7,403 |

The general-growth body additionally visits `memory_grow` with 3,121 rows. The pessimistic body additionally visits `memory_quote` with 3,487 rows. The general-growth helper remains marked **probably needs improvement** in the [efficiency review](Concrete-efficiency.md#general-growth-row-attribution). Copy-engine and declaration visits are additional and depend on payload length and alignment. The longest added tuple is fifteen words, below the current 52-word maximum.

The factory supplies four opcode-family bodies, independent of the five opcode bytes, byte lengths and source alignments. Namespace 21 metadata now uses the four [shared scratch declaration components](Concrete-declarations.md), registered once for RAM, stack, cold frame fields and log metadata. Coupled journal declarations retain their separate protocol.

## Input layout

All physical input carriers are 64-bit words; unused fields are pruned during compilation.

| Words | Meaning |
|---|---|
| 0–7 | Run, frame, code, clock, PC, remaining gas, stack height, code size |
| 8–11 | Next instruction word |
| 12–15, 16–19 | Offset and length EVM words |
| 20–23 | Authenticated context field 0x102 |
| 24–39 | Four topic words |
| 40–63 | Six prior metadata words |
| 64–75 | Reserved old journal-value hints; ignored |
| 76–78 | Previous offset, length and context timestamps |
| 79–82 | Previous topic timestamps |
| 83–86 | Previous common metadata, common journal, instruction and count timestamps |
| 87–92 | Committed count, journal head, allocator next owner, unused former next-dispatch slot, paid memory, source family byte |
| 93–95 | Expected helper gas, paid extent and failure bit |
| 96 | Previous journal frontier, checked against clock at word 3 |

## Refinement statement and composition boundary

The intended local statement is: given valid incoming execution control, a writable authenticated context, gas/memory bounds, exclusive count and coupled metadata/journal ownership, a fresh global allocator, and a correct shared copy engine, a completed component appends exactly the EVM log described above and charges its exact gas. Failure and rollback have exactly the count and private-staging effects described above. Every active resource history advances its timestamp strictly; inactive pairs cancel unchanged.

The statement assumes valid allocator, count, metadata and journal endpoints.
[Root admission](Concrete-root-admission.md) initializes the enclosing message;
[public output](Concrete-root-public.md) consumes the actual committed count and
payloads. The [whole-message interface](Concrete-message-witness.md) composes
these implementations. Proving the local statement and its frame/root
composition remains part of the deferred refinement phase.
