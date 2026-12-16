# Concrete BLAKE2F precompile

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This part of the [concrete library](Concrete.md) implements the native call at
address 9 from [EIP-152](https://eips.ethereum.org/EIPS/eip-152). It executes
finite Boolean matrices and witness kernels. The round count controls the
number of component visits; it does not select an unbounded local predicate.
The [input/output driver](../ZoltraakEVM/ZkEvm/Circuit/Blake2Precompile.lean)
and [round components](../src/programs/evm/blake2.rs) together implement the whole
compression call. BLAKE2F uses no distinguished cryptographic relation.

## Definition 1. Native input boundary

A **native input boundary** supplies the native-control tuple
(30, run, frame, clock, 9, 0, 0, gas, 0, 0, 0) and the frame's cold field
0x100. That field is the descriptor (source owner, byte offset, byte length,
source namespace). The [memory histories](Concrete-resources.md#memory-history)
authenticate both the descriptor and its source bytes.

Source namespace 0 denotes suspended-parent RAM. [CALL launch](Concrete-calls.md)
produces that descriptor and a fresh child frame, distinct from the source
owner. Source namespace 2 denotes immutable root input. The same driver
supports both namespaces and full 64-bit source offsets. A valid nonempty
source range has offset + length < 2⁶⁴. The CALL producer additionally supplies
its affordable RAM geometry; the driver imposes no 26-bit restriction on a
root input. The [root-result adapter](Concrete-root-native.md) transports its output halt. Authenticated root admission remains an external obligation.

Gas is strictly below 2³². The frame's output RAM is fresh and initially zero;
its [declaration boundary](Concrete-resources.md#memory-history) supplies at
least two words when execution succeeds. This output buffer retains its bytes
after the frame halts. Returning a view of mutable parent RAM would not supply
that lifetime.

## Definition 2. Compression parameters and charge

The **compression parameters** are encoded in exactly 213 input bytes:

| Byte range | Parameter | Encoding |
| --- | --- | --- |
| 0–3 | Round count R | Unsigned 32-bit, big-endian |
| 4–67 | Original chaining state h[0..7] | Eight little-endian 64-bit words |
| 68–195 | Message m[0..15] | Sixteen little-endian 64-bit words |
| 196–203 | Counter t₀ | Little-endian 64-bit |
| 204–211 | Counter t₁ | Little-endian 64-bit |
| 212 | Final-block indicator f | Exactly 0 or 1 |

The original chaining state is arbitrary input; it need not equal a standard
hash initialization state. The precompile supplies the compression function,
not a complete BLAKE2b byte-stream hash or its padding.

For valid length, the **compression charge** is R gas, deducted before any
round. Zero rounds is valid and still initializes and finalizes the work
vector. Invalid length, invalid f, or gas < R produces exceptional halt with
zero remaining gas and empty output. Invalid length requires no source-byte
access. The shared pessimistic body reads only the four-byte round header and
final indicator, using two or three active source-word interactions.

## Definition 3. Loaded work vector

A **loaded work vector** has v[0..7] = h[0..7] and v[8..15] = IV[0..7],
with v[12] XOR t₀, v[13] XOR t₁ and v[14] XOR (2⁶⁴−1) when f = 1.
IV is the fixed BLAKE2b initialization vector from
[RFC 7693](https://www.rfc-editor.org/rfc/rfc7693.html#section-3.2).

Thirty-two loader conformations select the source offset modulo 32. Each
uses fixed byte wiring to parse all parameters, with seven source-word reads
at alignments 0–11 and eight at alignments 12–31. They also authenticate the
cold descriptor, check the final indicator and gas, and advance all active
resource timestamps to the input clock. No input snapshot or read service
component is added. The next work-vector clock is input clock + 1.

## Definition 4. Compression cursor and round

A **compression cursor** is the 47-word tuple
(70, run, frame, clock, remaining gas, remaining rounds, schedule phase,
h[0..7], m[0..15], v[0..15]). The loader sets remaining rounds to R and
schedule phase to zero. Original h and m travel unchanged throughout the loop.

A **round** consumes a cursor with positive remaining rounds and a fixed
schedule phase p ∈ {0,…,9}. Ten physical components implement the ten fixed
SIGMA permutations from [RFC 7693](https://www.rfc-editor.org/rfc/rfc7693.html#section-2.7).
Each performs eight G mixes, first on columns and then on diagonals. Every mix
uses six additions modulo 2⁶⁴ and fixed rotations by 32, 24, 16 and 63 bits.
The [sparse addition construction](../src/dsl/mod.rs) materializes each result
and discards its final carry. It uses no integer-multiplication kernel.

The outgoing cursor has remaining rounds decreased by one, schedule phase
(p + 1) mod 10 and clock increased by one without overflow. The decrement is
a checked 32-bit addition equation: next remaining + 1 = previous remaining,
with no final carry. Thus a round cannot execute at zero. The physical input
includes the claimed next count; its value is constrained by this equation.
The physical phase slot is unused: each component's incoming and outgoing phase
fields are constants. Each visit has one cursor receive and one cursor send,
with no resource accesses or pure-function call receipt.

## Definition 5. Finalization and stable output

**Finalization** consumes a cursor whose remaining rounds field is exactly
zero. It computes h′[i] = h[i] XOR v[i] XOR v[i+8], for i ∈ {0,…,7}.
The 64 output bytes encode h′ as eight little-endian words. Fixed byte wiring
packs them into two EVM RAM words at child indices 0 and 1. Both writes
consume authenticated zero values at timestamps below the cursor clock and
write the result at that clock.

Finalization emits (16, run, frame, clock + 1, 0, remaining gas, frame, 0, 64),
the ordinary [successful frame halt](Concrete-resources.md#exceptional-opcodes-and-halt).
The [CALL-return consumer](Concrete-frames.md#definition-7-parent-resumption)
can expose the stable slice and copy the requested prefix to its parent.
There is no EVM memory-expansion charge for a native precompile's output.

## Definition 6. Components and resource bound

The factory has 35 Lean driver definitions: 32 successful loaders, one
wrong-length body, one shared pessimistic body and one finalizer. Ten Rust
round definitions bring the total to 45 physical component IDs, independent
of R. These components add no tuple longer than 47 words; the existing global
maximum remains 52, with rounded word axis 64.

| Component | Boolean rows | Witness words | Sends / receives |
| --- | ---: | ---: | ---: |
| Wrong length | 225 | 12 | 2 / 2 |
| Shared pessimistic body | 1,239 | 42 | 5 / 5 |
| Loader, alignments 0–11 | 1,075 | 59 | 9 / 9 |
| Loader, alignments 12–31 | 1,198 | 66 | 10 / 10 |
| Each round phase | 3,170 | 95 | 1 / 1 |
| Finalization | 194 | 50 | 3 / 3 |

Each round has 43,222 Boolean matrix terms. Its 48 modulo-64 additions contribute 3,072 rows; clock advancement
contributes 65 and the checked 32-bit decrement contributes 33. Rotation and
SIGMA selection are fixed wiring. A successful call takes R + 2 visits,
excluding resource declarations and the caller's entry/return protocol.
A failed input takes one visit and writes no output RAM. A twelve-round call
at alignment zero costs 39,309 Boolean rows across fourteen visits, before
resource declarations and caller entry/return costs.

## Definition 7. Executable witness coordinator

The [coordinator](../src/programs/evm/blake2_driver.rs) accepts an explicit
native input boundary and declared source words. It selects the matching
loader, follows the actual emitted cursor through R round visits, and runs
the finalizer. It computes no unconstrained compression oracle result.
Every visit executes its real witness kernel and checks its local matrices.
Memory updates must match the currently declared history, and the complete
permutation equation closes against the native request/halt and the touched
initial/final memory records. Omitted RAM words start at zero; immutable
source words require declarations. These declarations still require their
external authentication and ownership proof.

The component tool exposes this as `blake2 JOB.json`. The job supplies run,
frame, clock, gas, source namespace/owner/address/byte count, the cold descriptor
timestamp and initial memory words. The report returns the exact output,
halt, visit counts and touched initial/final memory records. The coordinator
also returns concrete witness frames to its Rust caller.

## Refinement statements and remaining obligations

The soundness statement to prove is: under the native input boundary,
closed owned histories and sufficient clock capacity, every complete accepted
execution either gives the exceptional result of [Definition 2](#definition-2-compression-parameters-and-charge),
or gives exactly F(R,h,m,t,f), gas − R and the stable output of
[Definition 5](#definition-5-finalization-and-stable-output). The input source
and all unrelated resource values are preserved. Completeness constructs
such a finite execution, with the visit bound from
[Definition 6](#definition-6-components-and-resource-bound).

Channel ownership reserves every possible channel flag 70 cursor payload, together
with the applicable native-control and frame-halt interfaces. It does not
reserve merely the ten installed round IDs. Root state/input authentication,
root frame admission/output binding, declaration composition and these
refinement proofs remain open. No new test/example theorem or baseline
Boolean proof is introduced.

Temporary actual executions cover four published Geth/EIP vectors (zero, one
and twelve rounds, including a nonfinal block), all 32 source alignments,
both source namespaces, a source range near the 64-bit endpoint and a tight
clock boundary. Six full compression executions match hashlib BLAKE2b digests
for independently padded one-block messages. Wrong lengths, invalid final
flags, insufficient gas and a maximum-u32 round quote take the required failure
path. Incorrect decrement witnesses, a round at zero, invalid timestamps and
insufficient clock capacity are rejected. The complete coordinator executions
close their memory and control boundaries; these are implementation evidence,
not the pending refinement proofs.

The complete immutable-input BLAKE2F execution also joins the zero-row root
adapter in the then-linked 542-component library. Its twelve actual round visits,
entry, finalization and adapter close the native request, root token and
initial/final resource histories against one namespace 0 root result.
