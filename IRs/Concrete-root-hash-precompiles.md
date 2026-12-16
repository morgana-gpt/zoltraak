# Root SHA-256 and RIPEMD-160 admission

## Definition 1. Root-native request

A **root-native request** is the existing native-control packet

`[30, run, rootFrame, clock, address, 0, 0, gas, 0, 0, 0]`,

with address 2 for SHA-256 or address 3 for RIPEMD-160. Its authenticated cold
field `0x100` is `[immutableOwner, byteOffset, byteLength, 2]`, describing the
selected immutable input in namespace 2. The
[four admission matrices](../ZoltraakEVM/ZkEvm/Circuit/RootHashPrecompiles.lean)
charge that complete length and enter the existing
[hash cursor/compression/output protocol](Concrete-hash-precompiles.md).
They add no hash implementation, input-copy loop, resource namespace or flag.

This wrapper covers the entire 64-bit input-length/gas classification for
root SHA/RIPEMD under gas<2³². It does not establish root-frame admission,
transaction validity, input authentication, fresh-owner allocation or root
state initialization. Those remain explicit
[boundary obligations](#definition-7-ownership-and-refinement-boundaries).

## Definition 2. Canonical gas and affordable length

The **admitted gas** is a canonical 32-bit value bound in the incoming
native-control port. The private gas carrier keeps its existing 64-bit input
arity, but discarded high private bits enter neither the control message nor
arithmetic. No separate 32 upper-gas pin rows are needed.

Let L=byteLength and w=ceil(L/32). The exact prices remain

* SHA-256: P(L)=60+12w.
* RIPEMD-160: P(L)=600+120w.

A **normal admission** requires gas≥P(L), with these canonical length bounds:

| Algorithm | Successful length carrier | Why discarded high lengths cannot be affordable |
| --- | --- | --- |
| SHA-256 | 34 bits. | P(2³⁴)=6442451004>2³²−1. |
| RIPEMD-160 | 31 bits. | P(2³¹)=8053064280>2³²−1. |

The cold-descriptor receive port contains the canonical low length, with all
higher bits zero. Matching it to the actual resource establishes the bound.
A private input with extra high length bits cannot authenticate an actual
longer descriptor through this port. The implementation does not use the
child driver’s 26-bit domain for root input.

Rounded word counts use 30 bits for SHA and 27 for RIPEMD. The constant price
products and base addition use 34-bit arithmetic before comparison with gas.
SHA uses 8w+4w; RIPEMD uses 128w−8w. Even RIPEMD's intermediate 128w retains all
its bits. The price's bit 32 remains visible: a price slightly above 2³² does
not wrap into an affordable quote.

At gas 2³²−1, the largest affordable lengths are 11,453,245,952 bytes for SHA and
1,145,324,448 bytes for RIPEMD. Their prices are 4,294,967,292 and 4,294,967,280.
Adding one byte raises their prices to 4,294,967,304 and 4,294,967,400, respectively.

## Definition 3. Complete out-of-gas classification

An **out-of-gas admission** authenticates the full 64-bit length in the cold
descriptor. Let H mean that any length bit above the algorithm's normal
carrier is nonzero, and let L₀ be its low 34/31 bits. It accepts exactly when

`H ∨ gas<P(L₀)`.

If H is false, P(L₀)=P(L), computed exactly. If H is true, the bounds in
[Definition 2](#definition-2-canonical-gas-and-affordable-length) already imply
P(L)>gas for every admitted 32-bit gas. This is a bounded classification of
the full mathematical price, not a wrapped full-length quote.

The failed path preserves the descriptor value and advances its timestamp,
then emits `[16, run, rootFrame, clock+1, 2, 0, 0, 0, 0]`. It reads no immutable input
word, allocates nothing and writes no output RAM. Full lengths through
2⁶⁴−1 therefore classify without iterating the input or narrowing it to 26 bits.
An affordable input cannot enter this failure path merely by choosing a bad
private offset: offset geometry does not participate in its gas predicate.

## Definition 4. Full source address and original bit length

The **source address** retains all 64 bits in both the authenticated descriptor
and normal hashing cursor. For nonempty input, normal admission checks
byteOffset+L<2⁶⁴ using a 65-bit sum. A malformed overflowing region is rejected,
rather than reclassified as insufficient gas. Source validity and the
descriptor's binding to the intended root input still belong to root admission.

Empty input authenticates its original descriptor offset unchanged and emits
cursor address 0. An offset of 2⁶⁴−1 is consequently harmless for an empty
slice. No source/frame inequality is imposed: namespace 2 input and namespace 0
output are distinct resources even when immutableOwner=rootFrame.

Normal admission emits the existing channel flag 66 cursor with namespace 2, remaining=L
and bitLength=8L. This bit length fits 37 bits for SHA and 34 for RIPEMD on the
normal domains and is retained exactly throughout streaming. The shared
padding loader encodes the original length, including after full input blocks;
it never substitutes the remaining tail length.

## Definition 5. Root result and endpoint token

A **root endpoint token** is `[72, run, rootFrame]`. Admission leaves it untouched.
Successful streaming writes the same stable 32-byte result to initially-zero
root-frame RAM word 0 as the child driver, then emits ordinary success halt 16.
An out-of-gas admission emits the ordinary empty failure halt above.

The separate published
[root halt adapter](https://github.com/morgana-gpt/zoltraak/blob/9f430b310f2ad9c8732230126ad369aeaa0be455/ZoltraakEVM/ZkEvm/Circuit/RootNative.lean#L18-L24)
joins that halt with the matching endpoint token and emits

`[71, run, rootFrame, clock, status, gas, 0, outputOwner, outputOffset, outputSize]`.

It adds no clock increment or Boolean rows. Thus a successful hash result is
namespace 0, owner rootFrame, offset 0, size 32; failure exposes an empty slice.
The descriptor's immutable input remains unchanged in value. Output RAM
declaration/final-history closure belongs to the root-frame producer, just
as it belongs to CALL launch for a native child.

## Definition 6. Matrix inputs and costs

The factory `rootHashPrecompileWorkers` exports exactly four matrices:

| Component | Boolean rows | Terms | Witness words |
| --- | ---: | ---: | ---: |
| `native_root_sha256_begin` | 547 | 2763 | 17 |
| `native_root_sha256_out_of_gas` | 348 | 1966 | 14 |
| `native_root_ripemd160_begin` | 476 | 2591 | 16 |
| `native_root_ripemd160_out_of_gas` | 289 | 1848 | 13 |

Every matrix has eight scalar inputs, preserving the child-entry layout:

`[run, rootFrame, clock, gas, immutableOwner, byteOffset, byteLength, descriptorTimestamp]`.

The descriptor timestamp is strictly below clock. Entry advances the clock
once. Success deducts the entire exact price immediately and initializes the
correct fixed chaining state. Normal and OOG both bind canonical 32-bit gas in the
native packet; only OOG binds all 64 length bits in its descriptor. Their
largest tuple is the existing 16-word cursor. The four local matrices total
1,660 rows and use no compression calls themselves; actual loader/compression,
output and declaration costs are the shared implementation's separate costs.

## Definition 7. Ownership and refinement boundaries

Root and child entry cannot exchange descriptors: the fourth descriptor limb
is literal 2 here and literal 0 in child admission. Every request, continuation
and pure compression call uses the existing owned hash protocol. No new
permission primitive or private endpoint channel is introduced. The root
endpoint owns its matching 72/71 boundary; it cannot be replaced by an
unrelated CALL-return token or private halt witness.

The root producer must bind native address, initial gas, actual immutable
input owner/slice/length and frame identity to the intended root invocation;
initialize cold field `0x100`, fresh output RAM and endpoint token; declare
and close the resource histories; and connect the exposed result to its root
claim. Transaction/account authentication and EVM root admission/finalization
remain outside these wrappers. The 64-bit gas-classification coverage does not
claim those state-authentication steps are implemented or proved.

The refinement statement to prove is: given these owned, authenticated
descriptor/control boundaries and valid shared hash implementations, normal
admission exists exactly for valid source geometry and gas≥P(L), while OOG
admission exists exactly for gas<P(L), for every 64-bit L and 32-bit gas.
Normal admission enters the correct namespace 2 hash of the selected slice
with exact original bit length and gas−P(L); failure preserves input resources
and emits the prescribed empty halt. Composition through execution result (channel flag 71) exposes
the same digest/status/gas. These Lean refinement and authentication proofs
remain separate work; no baseline Boolean-circuit proof is claimed.

Six actual complete root pipelines, three for each algorithm, closed through
the actual endpoint: empty input with maximum offset,73 bytes at 2⁴⁰+31, and
one byte at 2⁶⁴−2 spending exactly its available gas. Immutable source values,
original padding length, compression receipts,32-byte digest, root token and
output declarations all matched. Six OOG paths closed for one byte above the
maximum affordable length, the discarded-bit threshold, and length 2⁶⁴−1.
Four additional admission-only boundaries covered length 2²⁶+1 and the largest
affordable length, preserving their full address and bit length without
iterating huge loops. All sixteen jobs/boundaries had zero permutation
residuals; no full-hash result is claimed for the admission-only cases.
