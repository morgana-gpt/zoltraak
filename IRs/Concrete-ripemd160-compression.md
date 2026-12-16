# RIPEMD-160 compression kernel

This is the pure compression layer below the streaming RIPEMD-160 precompile
driver. One concrete Rust DSL component transforms a five-word chaining state
and one 64-byte block into the next state. It contains both parallel lines and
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
(67452301, efcdab 89, 98badcfe, 10325476, c 3d 2e 1f 0), written in hexadecimal.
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

## Definition 5. Concrete component and costs

`ripemd160_compress()` returns one `Definition`.
`definitions()` returns the single named pair
(`ripemd160_compress`, that definition). The ordinary pure-call receipt is
(0, componentId, eleven inputs, three outputs), sixteen words in total.
There are no child calls or additional resource interactions in this kernel.

The implementation uses sparse `wrapping_add32` result equations. It avoids
adding zero round constants and does not initialize an addition fold with an
unnecessary zero operand. It keeps all arithmetic at thirty-two bits while
using 64-bit carriers for packing.

| Quantity per compression invocation | Measured value |
| --- | ---: |
| Physical component IDs | 1 |
| Inputs / outputs | 11 / 3 words |
| Boolean rows | 23,904 |
| Boolean affine terms, including constants | 226,282 |
| Witness words | 693 |
| Native arithmetic / distinguished permutation rows | 0 |
| Longest pure receipt | 16 words |

The row count is 618 modular additions at thirty-two rows each, 128
nonlinear line steps at thirty-two products each, and thirty-two canonical
input checks: 618·32 + 128·32 + 32 = 23,904. Affine phase logic, rotations,
message selection and output packing add no Boolean-product rows. This
count includes both complete eighty-step lines and cross-line feed-forward;
it excludes driver padding, byte loading, gas and RAM declarations. The
kernel does not change the library's existing larger bus bound.

## Registration and refinement boundary

Shared registration adds `pub mod ripemd` to the EVM module and extends the
concrete circuit compiler's builtin list with `ripemd::definitions()`.
The existing name/signature mechanism then exposes the 11-to-3 pure callee
to DSL and Lean resource clients. No change to the existing SHA-256 module
or its packed-word ABI is required.

The refinement statement to prove is: for every canonical
[compression input](#definition-1-compression-input), a valid concrete
invocation returns exactly the RIPEMD-160 compression result defined by
the published algorithm; every such input admits a finite witness. Driver
correctness additionally binds source bytes, padding, block order and digest
serialization to these receipts. No formal proof connection is added here.

Temporary executable checks use sixteen actual compression witnesses. They
reproduce eight published digest vectors, including multi-block messages,
and a patterned 64-byte message. Each individual compression is also compared
against OpenSSL's independent `RIPEMD160_Transform`, including three arbitrary
state/block pairs covering zero, all-one and mixed words. The full digests
match the independent whole-message implementation. Actual matrix equations
and the complete pure receipt are checked, a modified arithmetic-witness bit
is rejected, and a noncanonical third input carrier is rejected. Working
matrices, receipts and witness frames are exported as temporary artifacts;
no test source or proof is added to the repository.
