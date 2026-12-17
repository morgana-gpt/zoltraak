# Packed 32-bit arithmetic results

[SHA compression](Concrete-sha256-compression.md) · [RIPEMD compression](Concrete-ripemd160-compression.md)

## Definition 1. Logical result and physical carrier

A **logical result** is the unsigned 32-bit value returned by
`Builder::wrapping_add32`. The operation enforces r = a + b mod 2³² using
the existing sparse carry equations. Its logical witness recipe register
contains r with zero upper bits, and callers continue to use that register
for arithmetic, return values and staged call arguments.

A **physical carrier** is one committed 64-bit witness word. When the builder
opts into result packing, two logical results r₀,r₁ share the carrier
p = r₀ + 2³²r₁. Logical result bit i maps to carrier bit i for r₀ and i+32
for r₁. Each result retains a 32-bit affine view; it does not acquire the
other result's bits as its own high half.

The mapping on the 64 materialized result bits is injective and changes only
their positions in the matrix. Replacing every result-bit reference by this
mapping preserves the carry equations and the input/output relation. It
adds no constraint rows or affine terms. An odd final result occupies the
low half of one carrier; its unused high half is omitted from all logical
views and ports, and the witness recipe fills it with zero.

## Definition 2. Pair lifetime and witness recipe

A **pending pair** contains a fresh physical carrier and its first logical
result. The carrier has one final recipe write, after both logical results
exist. A complete pair is written with existing word operations: rotate the
second unsigned result left by 32 bits, then XOR it with the first result.
The halves are disjoint, so this equals their packed sum. An odd pair is
finished with a copy of its first result.

The temporary rotation and original logical result registers stay virtual;
they do not add committed columns. No recipe reads an unfinished carrier.
For example, a staged call between the first and second additions reads the
ready logical first result. It does not wait for or read its future packed
carrier. The frame is committed after its carrier writes complete.

Every carrier is written once. There is no update that might erase an
earlier half, no mutation of an already emitted result bit and no shared
mutable word between independent witness groups. Kernel pruning sees the
carrier's ordinary word instruction and keeps both logical producers. The
existing interpreter, recursive Rust emitter and cached witness emitter use
their existing word-operation paths.

## Definition 3. Native consumers and aligned boxes

A **native consumer** is a witness instruction that computes in the binary
field, including a native product or an affine field operation. Before
emitting one, the builder finishes a pending odd pair. This guarantees its
physical carrier is ready even when a native consumer reconstructs a logical
word from its affine bit view. Native constraint projection uses the same
32 logical bits and their original basis weights, irrespective of which
physical half contains them.

An **aligned box** is an authored `Subcircuit` instance with its own aligned
register and matrix blocks. The parent finishes and resets its pending pair
before inserting the box, then starts a new pair for later results. Box
bodies keep their existing layout. Enabling result packing inside an
authored box is explicitly rejected: those layouts retain every logical
register in their declared block, so adding virtual packing registers there
would not produce the ordinary component's frame reduction.

## Definition 4. Scope and measured cost

The opt-in method is `Builder::pack_wrapping_add32_results`. Ordinary builders
retain their previous behavior until this method is called. The initial
users are the three SHA builders and six RIPEMD builders; component IDs,
pure call signatures, tuple words, visits, rows and terms remain unchanged.

| Component | Previous witness words | Packed witness words |
| --- | ---: | ---: |
| SHA wrapper | 76 | 72 |
| SHA schedule window | 56 | 32 |
| SHA eight-round group | 76 | 48 |
| RIPEMD wrapper | 46 | 41 |
| RIPEMD phase 0 | 131 | 75 |
| RIPEMD phases 1–3, each | 157 | 93 |
| RIPEMD phase 4 | 133 | 77 |

SHA executes 600 modular additions per block. Result packing saves exactly
300 committed words: 852 → 552 words across its twelve visits. RIPEMD
executes 618 additions and saves 309 words: 781 → 472 across six visits.
SHA retains 23,296 executed rows and 258,696 terms; RIPEMD retains 23,904
rows and 226,282 terms. Their internal port transfers remain 396 and 196
words per block respectively, counting both ends of every receipt.

The complete finalization library still has 897 IDs and 52-word tuples. Its
input and output axes remain fourteen bits: creation and SELFDESTRUCT have
larger spans than these hash components. This pass reduces the hash visits'
committed data; it does not claim another global-axis reduction.

## Definition 5. Implementation and validation

The [builder](../src/dsl/mod.rs) implements the pool and logical views.
[Native affine operations](../src/dsl/affine.rs) finish pending halves before
their instructions, and [subcircuit insertion](../src/dsl/subcircuit.rs)
enforces the box boundary. There is no new prover, instruction variant or
witness scheduler.

Focused validation evaluates the actual hash matrices and complete receipts
against the same independent digest values and malformed executions as
before packing. It additionally covers a native field instruction before
the second result exists, parent packing around a box, and rejection of
packing inside an authored box. A linked boundary program crosses an early
staged child call, a native product, box insertion and odd halves on four
64-bit input patterns. Compiled recursive Rust witnesses for those four
cases plus both hash compressions produce exactly the interpreter's return
values and committed frames. The cached Rust witness also produces identical
frames and values for all four staged boundary cases. No cryptographic
proof or runtime-speed claim is made by these matrix and recipe checks.
