# Packed hot execution control

## Definition 1. Logical execution control

The **execution-control record** names the current opcode and the values carried
between opcode components. Its ten fields are dispatch, run, clock, frame, code,
PC, remaining gas, stack height, original code size and paid memory words. The
[resource description](Concrete-resources.md#hot-context-fields-and-widths)
defines each field. The PC points immediately after the current opcode byte.

The encoding domain requires gas < 2³², height < 2¹¹ and paid words < 2²¹.
Reachable EVM stack heights additionally satisfy height ≤ 1024. Encoding an
11-bit height does not replace that semantic bound. The gas ceiling is the
admitted-message profile; memory-expansion charging supplies the paid-extent
bound. Run IDs, handles, timestamps, PC and original code size retain their
64-bit representations. Their bounds do not follow from the gas ceiling alone.

## Definition 2. Physical control tuple

Let P = gas + 2³²·height + 2⁴³·paid_words. The fields occupy disjoint bit ranges:

| Bits of P | Field | Width |
|---|---|---:|
| 0 through 31 | Remaining gas | 32 |
| 32 through 42 | Stack height | 11 |
| 43 through 63 | Paid memory words | 21 |

The physical permutation tuple is
(2, dispatch, run, clock, frame, code, PC, P, original_code_size).
It contains nine words, including the constant channel tag. The earlier tuple
contained eleven words, with gas, height and paid words in separate carriers.

On the encoding domain, decoding extracts the three disjoint slices, so
decode(encode(H)) = H for every execution-control record H. In particular,
encode(H₁) = encode(H₂) implies H₁ = H₂. Truncating arbitrary unbounded integers
would not have this property. This is the mathematical encoding obligation;
this change does not add a Lean proof of a complete EVM lowering.

Dispatch remains the opcode byte, with 65536 reserved for the shared fault
label. It is independent of a physical component ID. Packing does not combine
the code and frame handles or introduce an extra cold-context access.

## Compiler and witness boundary

Lean's explicit descriptors and kernel argument positions retain their logical
fields. The concrete Rust compiler applies the encoding uniformly to every
tag-2 send and receive. Other protocols keep their existing tuple layouts.
Computed outgoing fields are range-checked before encoding.

For direct incoming gas/height/paid-word arguments, the compiler also packs the
physical input witness. The relation reads three affine projections of a packed
word, with zero high bits, rather than retaining three zero-extended witness
words. Kernel arguments remain a recipe for producing that canonical witness;
they are not an additional public unpacked control interface. Consequently,
discarded high bits of a legacy recipe argument are not independently bound
source columns. Their absence must not be described as rejection of every
noncanonical host argument. The relation checks the canonical packed record.

The input-packing helper is used at the EVM Boolean-netlist boundary. It is not
a general rewrite for arbitrary native-field expressions over legacy inputs.
All protocol joins, including child entry, resumption and return, see the same
physical encoding. Saved cold continuations retain their logical field layout;
the control-producing component packs their recovered fields normally.

Four CALL-entry conformations multiplex one port between tag-2 execution
control and the tag-30 native precompile request. The compiler checks that
the native branch has zero in the three trailing legacy fields before using
the compact map. Its gas remains in the same position, and zero-padding gives
exactly the original native request. Recognizing only a literal tag-2 source
would miss these producers and break child-entry matching.

For bodies without authored subcircuit blocks, exact duplicate Boolean equations
and tautological zero equations are removed before selecting physical columns.
Structured blocks retain their declared row intervals. Removing repeated copies of an identical
equation preserves its solution set. This pass neither replaces integer
addition by XOR nor performs general algebraic constraint elimination.

## Measured scope

The comparison below uses the same 922-component source export and the same
853 physical IDs included in the human review catalogue. It isolates compact
control inputs/ports and duplicate-equation elimination from the separate code
padding, scratch-declaration and integer-backend changes.

| Quantity | Earlier compiler | Packed compiler |
|---|---:|---:|
| Review witness-word sum | 44,731 | 44,411 |
| Review Boolean-row sum | 1,032,094 | 1,020,579 |
| Review Boolean-term sum | 6,268,572 | 6,251,567 |
| Execution-control tuple words | 11 | 9 |
| Physical component IDs added | 0 | 0 |

These are static sums across distinct components, not visit-weighted proving
costs. For ADD, the frame changes from 41 to 39 words, Boolean rows from 1,175
to 1,091, and Boolean terms from 6,636 to 6,554. JUMP changes from 26 to 24
words and 683 to 599 rows. An ordinary opcode control receive/send pair has
four fewer explicit tuple positions.

The backend still rounds its global bus width to 64 words because other
protocols contain longer tuples. A smaller control tuple does not by itself
shrink that global axis or establish a proportional speedup. Compare actual
packed witness geometry and whole-message proofs before claiming runtime gains.

The maintained [message replay](Concrete-message-replay.md) regenerated a
428-visit nested CALL success and a 277-visit nested CALL rollback, including
storage authentication and fixed public output/gas/root claims. All actual
local equations and complete public/permutation boundaries pass. Boolean rows
fall from 304,949 to 302,968 and from 222,735 to 220,754, respectively. These
are executable relation/closure checks, not backend proof timings.
