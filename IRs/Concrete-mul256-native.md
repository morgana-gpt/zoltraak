# Distinguished full integer product

The native `Mul256` relation checks a·b=c+2²⁵⁶d as an integer equation, with
0≤a,b,c,d<2²⁵⁶. Each integer has four64-bit limbs in low-limb-first order.
The relation covers the full512-bit product. It is separate from the backend's
carryless binary-field multiplication and from the distinguished Keccak-f.

## Definition 1. Component and call

Exactly one canonical component has this relation. Its16-word frame is
`[a4,b4,c4,d4]`; its incoming ordinary call receipt is
`[0,componentId,a4,b4,c4,d4]`. It has no Boolean multiplication rows or additional
resource protocol. Source validation checks the complete canonical component,
including frame width, ports and fixed component ID, and rejects duplicates.

`programs::mul256::definition()` provides a compiled8→8 witness adapter:
arguments `[a4,b4]`, results `[c4,d4]`. The CPU recipe computes those words using
bounded128-bit temporaries. Each temporary is at most2¹²⁸−1. This recipe supplies
witness values; the distinguished product relation authenticates them. Local
execution validation also checks every claimed limb against the full product.

## Definition 2. Committed proof

The integration ports the published production implementation from
[BitZ branch c2cf93c](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/README.md#L45-L88),
with its pinned dependencies and license. It adapts the existing prover and
verifier hooks to the current structured execution transcript.

All live native products share one padded power-of-two domain. A seed sampled
after commitment and out-of-domain sampling selects the BitZ prime reduction.
Two independently seeded complete reductions are mandatory. Both terminal binary
queries are reduced to points and mixed into the same WHIR opening as the
execution witness and Keccak endpoints. The fixed native format marker is
`Mul256-2check-v1`; older one-check proofs are rejected. See
[the explicit soundness budget](Concrete-bitz-soundness.md). Its squared
repetition bound is interactive/private-randomness only; concrete125-bit
Fiat–Shamir random-oracle security is not established by the two-check code. Only live instances are
committed; zero-padding contributes no additional opening. The header checks
the exact16-lane tile layout and coverage of every live native frame.

The current native verifier checks the real BitZ subproof, including the shared
opening. Recursive circuit verification and symbolic/Lean extraction of active
BitZ are unsupported and explicitly rejected. The aggregate constructor rejects
such programs; generic symbolic transcripts cannot silently omit the relation.
The upstream dynamic prime field remains protected by its lock and dedicated
pool. The inherited prime-reduction soundness scope is described in the
[pinned BitZ documentation](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/README.md#L9-L18).

## Definition 3. Maintained executable probe

`tools/mul256-proof` takes a JSON list of independent claims, each with fields
`a`, `b`, `c`, `d`, each a four-element u64 array. It proves their ordinary calls
and verifies the resulting execution proof. The public probe supports1…64
claims; the backend's native batch is not restricted to this probe limit.
The claims are public at both call endpoints. Proving does not admit them by a
host-side product comparison: a false claimed product reaches and fails the
actual BitZ reduction.

```text
mul256-proof CLAIMS.json OUTPUT_DIRECTORY
mul256-proof verify OUTPUT_DIRECTORY
mul256-proof runtime CLAIMS.json
mul256-proof codegen OUTPUT.rs
mul256-proof arithmetic PROBES.json OUTPUT_DIRECTORY
mul256-proof CLAIMS.json OUTPUT_DIRECTORY --keccak
```

The output directory contains source program, statement, header, actual frames,
proof bytes and a report. `runtime` separately checks the compiled8→8 adapter
against supplied independent claims. `--keccak` additionally includes a genuine
Keccak-f call, exercising both distinguished relations and their shared opening.
These are small public correctness probes, rather than whole-message benchmarks.
Caches and proof artifacts are retained on disk in `.local/bitz/validation/`.

The initial one-check correctness probes passed batches1,3 and17, including
17→32 padding, and three products together with Keccak. Those historical proof
bytes are superseded by the mandatory two-check format; current measurements
are recorded in the separate soundness handoff. The17 independent runtime cases pass through the native adapter.
False low/high product limbs reject inside the BitZ prover; corrupted proof
bytes, a changed public product and an incomplete native tile block reject in
verification. The probes include zero, maximal and independent random factors.

## Definition 4. Scalar arithmetic linking

The EVM compiler replaces the existing `integer_mul256_wide` component in its
original slot by `Mul256`. Its8→8 signature and18-word receipt are unchanged.
Every existing component name, physical ID and helper order, including Keccak,
is preserved. The crate-private linker interleaves this native component with
ordinary components; it does not append another product component.

The32/64/128-bit full and truncated product helpers, and the low256 helper,
structurally zero-pad their bounded operands, call that fixed component, and
return the required limbs. They have zero Boolean rows. Legacy Boolean product
factories remain available as reference functions; the active EVM compiler does
not select them. Generated Rust witnesses use the public runtime recipe rather
than a path into the generating crate. An actual runtime-only generated caller
executes maximal factors and records both its own frame and the native frame.

Division, signed division, modular arithmetic and EXP retain their existing
source components and control/resource semantics. General division still checks
the complete512-bit reconstruction and r<d for a nonzero divisor; normalization
retains its total zero-divisor behavior. The four divisor buckets structurally
pad Q to5−k limbs and D to k limbs, call the native full product, and retain all320
potentially nonzero product bits. Since Q·D+R<2³²⁰ at those widths, comparing every
reconstructed bit and checking R<D rules out overflow. Outside a bucket the pure
function still returns zero quotient and remainder; its opcode component checks
the actual magnitude divisor's selected interval. Signed absolute values/signs,
minimum/−1 cases, modulus0/1 behavior and the modular768-bit reconstruction remain.

The table counts each helper and all its callees. Native products are counted
separately because their committed BitZ proof has a real cost; zero Boolean rows
does not mean a free multiplication. Opcode/resource costs are additional.

|Helper|Previous Boolean rows|Current Boolean rows|Native products|Current visits|
|---|---:|---:|---:|---:|
|full32|2016|0|1|2|
|full64 / full128 / full256|6466 /20232 /62362|0|1|2 /2 /1|
|low32 / low64 / low128 / low256|1024 /4127 /14847 /50181|0|1|2|
|divrem64 / divrem256|6914 /64154|448 /1792|1|3 /2|
|bucket1 /2 /3 /4|34304 /51072 /51136 /34496|1280 /1344 /1408 /1472|1|2|
|ADDMOD64 /256|7105 /64729|639 /2367|1|3 /2|
|MULMOD64 /256|20101 /189901|703 /2815|3|7 /4|

The focused current48-source-component export links83 total components, with
native product at ID51 and Keccak at ID82. Its source and costs remain on disk in
`.local/bitz/arithmetic/`. Actual replay passes108 bucket-helper cases with12
rejections;116 division cases with48 rejections;42 MUL cases with23 rejections;
28 modular-helper cases with18 rejections;20 modular opcode cases with7
rejections;12 declaration-closed modular pipelines;18 EXP helper jobs with4
rejections; and10 EXP opcode/pipeline cases with6 rejections. These include
PUSH→operation→halt→real declarations, signed boundaries, wrong intervals,
malicious quotient/remainder advice and public stack/receipt mismatches.

`arithmetic` takes independent `{component,arguments,expected}` public calls. It
runs the current EVM helper implementations and proves their actual active
matrices and native frames, retaining their physical IDs. Unvisited Boolean
components are replaced by inactive empty components for this small correctness
probe; it is not a whole-library performance benchmark. A full256 product,
bucket4 divrem and MULMOD64 proof passes with five native products,205 packed
words and67681 proof bytes; an independently changed expected high limb fails
the committed permutation check. No host comparison admits the expected result.

## Definition 5. Precompile dependencies


The admitted reference is Osaka, as fixed by
[the native-address profile](https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/ZkEvm/EVM/Frames.lean#L6-L7)
and [the explicit Osaka primitive adapter](https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/Reference/Primitives.lean#L7-L48).
Already implemented native families2/3/4/9 remain. The remaining14 are:

|Addresses|Required arithmetic-dependent paths|
|---|---|
|1|ECRECOVER over secp256k1|
|5|MODEXP with Osaka EIP7823 operand caps and EIP7883 gas|
|6/7/8|BN254 addition, scalar multiplication and pairing; Istanbul gas|
|10|KZG point evaluation; Cancun parsing, versioned hash and pairing constants|
|11/12/13/14/15/16/17|BLS12-381 G1/G2 addition/MSM, pairing and maps; Prague EIP2537|
|256|P256VERIFY; Osaka activation,6900gas and empty output on invalid input|

The dependency sequence is exact wide products, checked modular arithmetic,
field/curve operations, then complete streaming/native entry/output protocols.
BN254/secp256k1/P256 fit256-bit fields; BLS/KZG require wider limb composition.
None of these remaining driver bodies is claimed implemented by this backend
slice. Keccak-f remains distinguished; no baseline Boolean bigint multiplier
or new proof-theorem campaign is introduced.
