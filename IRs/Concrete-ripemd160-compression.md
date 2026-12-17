# RIPEMD-160 compression kernel

This is the pure compression layer below the streaming RIPEMD-160 precompile
driver. A public Rust DSL wrapper composes five fixed phase components to
transform a five-word chaining state and one 64-byte block into the next state.
The phase components contain both parallel lines; the wrapper applies
feed-forward. The driver supplies byte parsing, padding, gas, source histories
and final output placement; the kernel has no memory ports or resource cursor.

## Definition 1. Compression input

A **chaining state** is H=(h₀,h₁,h₂,h₃,h₄), with each hᵢ an unsigned 32-bit
integer. A **message block** is M=(m₀,…,m₁₅), also unsigned 32-bit integers.
The precompile interprets consecutive groups of four source bytes as these
message words in little-endian order.

The pure function `ripemd160_compress` has eleven 64-bit inputs:

| Input position | Numeric value |
| --- | --- |
| 0 | h₀ + 2³²h₁. |
| 1 | h₂ + 2³²h₃. |
| 2 | h₄, with its upper thirty-two bits checked zero. |
| 3+i, 0 ≤ i < 8 | m₂ᵢ + 2³²m₂ᵢ₊₁. |

The third state carrier is canonical: a nonzero upper half is rejected,
rather than silently ignored. Every bit of each message carrier is meaningful.
These are numeric paired words, not EVM big-endian limbs or digest bytes.

## Definition 2. Compression result and digest encoding

The result is the next [chaining state](#definition-1-compression-input),
packed in three carriers by the same rule. The third output's upper half is
zero by construction. The kernel accepts arbitrary chaining states and does
not hardwire the initial value into its arithmetic.

`RIPEMD160_INITIAL_STATE` exposes the standard initialization
(67452301, efcdab89, 98badcfe, 10325476, c3d2e1f0), written in hexadecimal.
For a complete hash, the driver iterates compression from that state over
properly padded blocks. Final digest bytes serialize h₀ through h₄ in
little-endian order. The EVM precompile then prefixes twelve zero bytes to
that twenty-byte digest; the kernel itself returns the state carriers.

The algorithm, schedules and digest vectors are checked against the
[designers' RIPEMD-160 pseudocode](https://homes.esat.kuleuven.be/~bosselae/ripemd/rmd160.txt)
and [published RIPEMD-160 page](https://homes.esat.kuleuven.be/~bosselae/ripemd160.html).

## Definition 3. One parallel-line step

Each line holds five working words (A,B,C,D,E). A **line step** computes
T=rotlₛ(A+f(B,C,D)+mᵣ+K)+E and replaces the working state with
(E,T,B,rotl₁₀(C),D). Every addition is modulo 2³². Both lines start from
the same [input chaining state](#definition-1-compression-input) and perform
eighty steps, in five phases of sixteen. The right line uses the reversed
Boolean-phase order and its own fixed message, rotation and constant tables.

The Boolean functions are implemented using these equivalent forms, with
complements restricted to thirty-two bits:

| Phase | Function of x,y,z |
| --- | --- |
| 0 | x ⊕ y ⊕ z. |
| 1 | z ⊕ (x ∧ (y ⊕ z)). |
| 2 | (x ∧ y) ⊕ ¬y ⊕ z. |
| 3 | y ⊕ (z ∧ (x ⊕ y)). |
| 4 | x ⊕ (y ∧ z) ⊕ ¬z. |

Phase 0 is affine; each other phase needs one Boolean product per bit.
Fixed rotations and working-register permutations are bit wiring. All
indices and rotation counts are selected while constructing the component,
without a variable barrel shift, message-schedule RAM or per-round dispatch.

## Definition 4. Feed-forward

Let (A,B,C,D,E) and (A′,B′,C′,D′,E′) be the two final working states.
The outgoing chaining words are, in order,
(h₁+C+D′, h₂+D+E′, h₃+E+A′, h₄+A+B′, h₀+B+C′), modulo 2³².
Every hᵢ in this expression is from the original input state. The two lines
are therefore combined across registers, rather than independently added
back to their inputs.

## Definition 5. Phase component and call receipt

A **phase component** performs sixteen consecutive
[line steps](#definition-3-one-parallel-line-step) on each of the two lines.
There are five fixed phase components. Each fixes its Boolean functions,
message indices, rotations and additive constants in its own matrix. They
contain no variable shift, message-schedule RAM or per-step dispatch.

The first phase takes the eleven public compression inputs and duplicates
the five chaining words locally into both lines. It returns ten working
words packed consecutively into five full 64-bit carriers. Phases 1 through
4 take these five carriers followed by the eight message carriers, and return
five carriers in the same layout. Every numeric working word is a 32-bit
slice of an input carrier or a bounded 32-bit result. The carrier crossing
from the left line's fifth word to the right line's first word uses both halves.

The **public wrapper** retains its initial chaining state, calls phases 0
through 4 exactly once in order, and applies the
[cross-line feed-forward](#definition-4-feed-forward). It keeps the historical
`ripemd160_compress` component ID and eleven-input/three-output interface.
The five internal component IDs append after the shared SHA helpers; no
existing component ID changes.

A **call receipt** is `[0, componentId, arguments…, results…]`. The first
phase's receipt has eighteen words; later phase receipts have twenty. The
literal phase component ID selects the fixed constants, permutations and
rotations. The complete state, message and results participate in the receipt.
A different valid phase body with the same arity cannot satisfy that receipt.
The wrapper alone checks the canonical upper half of the original third
state carrier; the first phase slices its five numeric words from that
already constrained public input.

## Definition 6. Compiled costs and layout choice

The implementation uses sparse `wrapping_add32` result equations, avoids
adding zero round constants and keeps all arithmetic at thirty-two bits.

| Component | Boolean rows | Boolean terms | Witness words | Port words per visit |
| --- | ---: | ---: | ---: | ---: |
| Public wrapper | 352 | 3,162 | 41 | 114 |
| Phase 0 | 4,096 | 42,128 | 75 | 18 |
| Phase 1 | 5,120 | 45,200 | 93 | 20 |
| Phase 2 | 5,120 | 48,288 | 93 | 20 |
| Phase 3 | 5,120 | 45,296 | 93 | 20 |
| Phase 4 | 4,096 | 42,208 | 77 | 20 |
| Total, one visit to each | 23,904 | 226,282 | 472 | 212 |

The previous single component used the same 23,904 rows and 226,282 terms in
one visit with 693 witness words. The phase representation has six IDs and
six visits, with a maximum frame of 93 words. Before
[packing arithmetic results](Concrete-packed-u32.md), its frames totaled
781 witness words with a maximum of 157. Packing the 618 executed 32-bit
addition results in pairs saves 309 words, yielding 472 per block: 221 fewer
than the original monolith. The decomposition adds 196 internal port words: 2×18 + 4×2×20. Its public receipt
remains sixteen words, so the family itself has 212 port words and its
unchanged external caller contributes another sixteen.

The arithmetic count remains 618 modular additions at thirty-two rows each,
128 nonlinear line steps at thirty-two products each, and thirty-two
canonical input checks: 618×32 + 128×32 + 32 = 23,904. Fixed rotations,
message selection and packing add no Boolean-product rows.

A genuinely shared variable-rotation step would require selecting rotations
in addition to its arithmetic. Even using only four varying shift bits for
RIPEMD's rotation range, a straightforward 32-bit barrel rotation adds
128 Boolean rows per step, or 20,480 rows per complete compression. It would
also create 160 step calls. The chosen five fixed phase IDs preserve the
original executed arithmetic while reducing the largest rarely visited
matrix and its frame. The phases themselves are each visited once per block;
this choice reduces peak component size rather than increasing reuse within
one compression. These alternative-step costs are analytic, not backend
proof timings.

## Definition 7. Implementation and refinement boundary

The [Rust definitions](../src/programs/evm/ripemd.rs) contain the public wrapper
and five phase matrices. The [EVM linker](../src/programs/evm/circuit.rs)
appends the phase definitions. Existing Lean drivers and the
[streaming coordinator](../src/programs/evm/hash_precompiles.rs) keep the
public compression interface and collect all child frames.

The refinement statement to prove is: for every canonical
[compression input](#definition-1-compression-input), a valid concrete
invocation returns exactly the RIPEMD-160 compression result defined by
the published algorithm; every such input admits a finite witness. Driver
correctness additionally binds source bytes, padding, block order and digest
serialization to these receipts. No formal proof connection is added here.

The maintained [inspection command](../examples/hash_kernels.rs) evaluates
actual matrices and complete receipt balance for independent RIPEMD digest
values at lengths 0, 3, 55, 56, 64, 100 and 1016 bytes, covering 26 compression
blocks. It also constructs locally valid child executions with changed
state, message, returned result, or a different fixed phase body with
different constants. Complete receipt matching rejects all four; a
noncanonical original third carrier is rejected by the wrapper's actual
matrix equations. Host expected hashes are independent comparison values,
never witness or acceptance oracles. This validation does not generate a
cryptographic proof.

Run `cargo run --release --no-default-features --example hash_kernels` for
both hash families. Supplying the current exported circuit JSON as its final
argument additionally compiles the whole library, reports frame/row axes,
and runs both actual streaming coordinators on `abc`, including their child
call receipts and resource-boundary checks.
