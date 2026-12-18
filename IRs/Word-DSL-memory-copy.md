# Memory charging and pure byte-copy fragments

## Paid extent

The **paid extent** is the number of 32-byte EVM memory words whose expansion
charge has already been deducted. It is a 21-bit unsigned integer. Remaining
gas is a 32-bit unsigned integer. The expansion cost at extent w is
C(w) = 3w + floor(w² / 512).

An offset and a count are each EVM words, represented by four little-endian
64-bit limbs. A successful nonempty range has its offset and count below
2²⁶ and its required extent ceil((offset + count) / 32) below 2²¹. The complete
required extent and complete cost difference are checked before the gas
subtraction. They are not truncated to make an unaffordable request succeed.
An empty range ignores its offset, including its upper limbs.

## Callable memory helpers

The following are pure callable contracts. Their arguments and returned
values are authenticated by the word-DSL linker. They do not read or write
memory and do not manufacture resource histories.

| Callable | Arguments | Results | Source conformations |
| --- | --- | --- | --- |
| `frame_gas_admit` | gas | gas | One; enforces the initial 32-bit gas bound |
| `memory_expand` | gas, old extent, offset[4], count[4] | gas after charge, paid extent | Empty; already paid; growing and funded |
| `memory_grow_one` | gas, old extent, new extent | gas after charge, new extent | One; new extent must be old extent + 1 |
| `memory_quote` | gas, old extent, offset[4], count[4] | quoted gas, quoted extent, failed | Empty; already paid; growing and funded; growing and unfunded; invalid geometry |

The three `memory_expand` conformations share the same 10-argument,
two-result ABI. The five `memory_quote` conformations share the same
10-argument, three-result ABI. A caller uses the logical callable name,
independently of the source conformation implementing it.

Every successful growth immediately deducts C(new extent) − C(old extent).
The current general growth body uses two exact Narrow21 integer squares.
The one-word specialization uses one Narrow21 square and the identity
C(w + 1) − C(w) = 3 + floor((2w + 1 + (w² mod 512)) / 512).
These are explicit implementation costs. A smaller square or a product
rewrite could improve them; that optimization is not part of this migration.

## Failed quotes

The **failed** result is a canonical Boolean word. When it is zero, a quote
has the same result as successful `memory_expand`. When it is one, quoted
gas is zero and the quoted extent cannot authorize successful execution.

For compatibility with the preceding helper contract, an invalid nonempty
geometry retains a truncated extent in this failed result. Let o and n be
the low 26 bits of the offset and count, and let r = ceil((o + n) / 32).
The failed extent is r mod 2²¹ when r exceeds the old paid extent, and the
old paid extent otherwise. The failure guard checks every discarded offset
and count bit and every discarded extent bit. This truncated value only
exists in a result whose failed flag is one.

## Byte order and checked windows

A **Word256** has four little-endian 64-bit limbs. Its byte sequence here is
the EVM big-endian byte sequence, beginning with the highest limb's highest
byte. For two consecutive words `first` and `second`, a **word window** at
byte offset b is the 32-byte subsequence starting at b in `first || second`.

`WordWindow.fragment` has four public whole-limb conformations q ∈ {0,1,2,3}.
Each checks b = 8q + r with r < 8. One variable mask is shared across the
four limbs. `WordWindow.shiftRight` uses the same checked decomposition to
shift a word right by 8b bits, filling the upper bytes with zero. Neither
fragment introduces resource accesses or calls.

`BytePrefix.fragment` returns the mask whose first min(count, 32) bytes are
ones. It accepts every 64-bit count, including zero and values above 32.
Four canonical threshold flags and one partial-limb mask implement this
without a separate count-alignment conformation. It does not right-align a
prefix. A PUSH client that already extracts 32 bytes can discard its unwanted
suffix by right-shifting, without first materializing a prefix mask.

## Pure copy contracts

`copy_tail` takes old[4], first[4], second[4], source offset, target offset,
and count: 15 arguments and four results. The result begins as the old word;
for each j < count, its byte at target offset + j becomes the byte at source
offset + j of `first || second`. All other bytes remain unchanged.

`copy_fragment` adds valid count as its sixteenth argument. For j < valid
count it copies the source byte. For valid count ≤ j < count it writes zero.
Bytes outside the target interval remain unchanged. Both contracts check
source and target offsets below 32, target offset + count ≤ 32, and, where
present, valid count ≤ count.

Each callable has 4 × 4 source/target whole-limb conformations. Dynamic count
uses shared masks; it does not add another conformation axis. These 32 source
bodies use the existing Mask, And, FieldMul and Add families. They are not 32
new proof-system chiplets. Opcode clients remain responsible for resource
reads, writes, timestamps, copying across multiple target words, overlap
direction, and zero-padding beyond an input's declared length.

## Validation boundary

The retained validation covers independent integer charging and byte-array
references, checked conformation selection, and complete WHIR proofs with
public callable arguments and results. It does not establish full EVM
execution or world-state equivalence. No formal theorem or example theorem
was added for this migration.
