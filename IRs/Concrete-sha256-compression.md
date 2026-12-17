# SHA-256 compression components

[Hash precompile driver](Concrete-hash-precompiles.md) · [Packed arithmetic results](Concrete-packed-u32.md) · [Component catalogue](Concrete-components.csv)

## Definition 1. Compression input and result

A **SHA-256 compression input** consists of eight 32-bit chaining words and
sixteen 32-bit message words. A **packed pair** contains the earlier word in
bits 0–31 and the later word in bits 32–63. The public `sha256_compress`
component takes four packed chaining pairs followed by eight packed message
pairs, and returns four packed chaining pairs. Its result is the FIPS 180-4
compression result, including feed-forward, for this one block.

Byte order, input padding, initial chaining values, precompile gas and memory
accesses belong to the [hash precompile driver](Concrete-hash-precompiles.md).
Compression is a pure function: its internal calls have no resource ports or
resource-clock increments.

## Definition 2. Schedule window

A **schedule window** contains sixteen consecutive numeric SHA schedule words,
represented by eight [packed pairs](#definition-1-compression-input-and-result).
The shared `sha256_schedule16` component takes one schedule window and returns
the following window. For each next index i it enforces

Wᵢ = Wᵢ₋₁₆ + σ₀(Wᵢ₋₁₅) + Wᵢ₋₇ + σ₁(Wᵢ₋₂) mod 2³²,

where σ₀(x) = rotr₇(x) XOR rotr₁₈(x) XOR (x >> 3), and
σ₁(x) = rotr₁₇(x) XOR rotr₁₉(x) XOR (x >> 10).
New words become available to later indices in the same call. Three calls
therefore extend the input message W₀,…,W₁₅ to W₁₆,…,W₆₃.

## Definition 3. Round group

A **round group** is eight consecutive SHA rounds. The shared
`sha256_rounds8` component takes four packed working-state pairs, four packed
schedule pairs, and four packed round-constant pairs. It returns four packed
working-state pairs after the eight rounds. The rotations and Boolean
functions are fixed SHA wiring; additions wrap modulo 2³².

Each input is a full 64-bit physical witness carrier. Taking its low and high
32-bit slices defines both numeric words without assuming an unchecked word
bound. Output pairs pack two already bounded 32-bit arithmetic results. State,
message and constant transport therefore uses both halves of every carrier.

The public wrapper makes eight calls to this same component. At each call it
places the corresponding eight literal FIPS round constants in the complete
call receipt. The shared component can compute with arbitrary constant inputs
in isolation; a compression execution accepts only the literal constant block
bound by its caller. There is no private or unauthenticated constant table.

## Definition 4. Composition and receipts

The public wrapper retains its initial chaining state, calls two
[round groups](#definition-3-round-group) per
[schedule window](#definition-2-schedule-window), and requests a new window
after each of the first three windows. It then performs eight feed-forward
additions against the retained initial state.

An internal **call receipt** is `[0, componentId, arguments…, results…]`.
Both internal components have 18-word receipts: schedule takes eight carriers
and returns eight; a round group takes twelve and returns four. The wrapper
sends each receipt and the invoked component receives the identical receipt.
All arguments and results participate, including the constants, all schedule
words and every working-state word. A locally valid child for different
constants or a different schedule cannot match the wrapper's receipt.

The public wrapper keeps its historical component ID and 12-input/4-output
signature. The two internal component IDs append after the historical Keccak
component, preserving all existing builtin and exported component IDs.

## Definition 5. Compiled cost and tradeoff

The following measurements use the same compiler, before and after this
program change. A Boolean term is one variable occurrence or constant in a
row's three affine forms; a witness word is one 64-bit physical carrier.

| Representation | IDs | Static Boolean rows | Static Boolean terms | Maximum witness words |
| --- | ---: | ---: | ---: | ---: |
| Original monolithic compression | 1 | 26,880 | 279,191 | 788 |
| Monolithic compression with identity additions removed | 1 | 23,296 | 254,663 | 676 |
| Shared family before result packing | 3 | 4,096 | 47,328 | 76 |
| Shared family with packed arithmetic results | 3 | 4,096 | 47,328 | 72 |

| Component | Rows | Terms | Witness words | Visits per block | Port words per visit |
| --- | ---: | ---: | ---: | ---: | ---: |
| `sha256_compress` | 256 | 2,504 | 72 | 1 | 216 |
| `sha256_schedule16` | 1,536 | 20,480 | 32 | 3 | 18 |
| `sha256_rounds8` | 2,304 | 24,344 | 48 | 8 | 18 |

One block executes 23,296 rows, 258,696 terms, 552 witness words and twelve
component visits. Its internal receipts transfer 396 words counting both
caller and callee: 3×2×18 for schedule and 8×2×18 for round groups. Adding the
public wrapper's receiving receipt gives 414 port words within this family;
the unchanged external caller contributes another eighteen.

The smaller static matrices cost 4,033 additional executed terms compared
with the identity-cleaned monolith. The round constants are now inputs to
one shared matrix, so their terms cannot all specialize away. Packing the
600 executed 32-bit addition results in pairs reduces witness words from
852 to 552 without changing rows, terms or ports. This is 124 fewer witness
words than the identity-cleaned monolith, and 236 fewer than the original
monolith. Relative to the original, executed rows fall by 3,584 and terms by
20,495. The monolith figures above precede this result-packing change.

For an eight-round versus sixteen-round shared body, the arithmetic count per
block is unchanged. A sixteen-round body would use 6,400 static arithmetic
rows, eight visits and 316 internal port words; the chosen eight-round body
uses 4,096 rows, twelve visits and 396 words, and reuses its round matrix eight
times per block. These alternative-body numbers are analytic, not compiled
backend timings. Actual proof timing remains to be measured. SHA sharing
alone leaves monolithic RIPEMD's larger frame and row spans. With the
[five RIPEMD phases](Concrete-ripemd160-compression.md), whole-library
inspection of the finalization export gives a maximum frame of 246 words
(15,744 input positions) and a maximum output span of 8,616 rows. The input
and output axes both have fourteen bits, down from sixteen and fifteen.
Creation's transfer component sets the input maximum, and SELFDESTRUCT sets
the output maximum. The tuple width remains 52; seven appended helper IDs
increase this library from 890 to 897 components.

## Definition 6. Implementation and executable validation

The [Rust definitions](../src/programs/evm/hash_words.rs) contain the wrapper
and the two internal matrices. The [EVM linker](../src/programs/evm/circuit.rs)
appends the internal definitions. Existing Lean driver calls and the
[streaming coordinator](../src/programs/evm/hash_precompiles.rs) keep their
public compression interface and include the complete recursive call frames.

The maintained [inspection command](../examples/hash_kernels.rs) evaluates
the actual compiled matrices and complete receipt multiset for independent
SHA values at message lengths 0, 3, 55, 56, 64, 100 and 1016 bytes. The padding
boundaries require 26 block compressions in total. Its three malformed
executions retain locally valid child matrices while changing a constant,
schedule input, or returned result; complete receipt matching rejects each.
This is executable matrix validation, not a generated cryptographic proof.

Run `cargo run --release --no-default-features --example hash_kernels` to
inspect the current costs and repeat these focused validations.
