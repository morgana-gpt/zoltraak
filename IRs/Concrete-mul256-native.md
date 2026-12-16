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
The terminal binary query is reduced to a point and mixed into the same WHIR
opening as the execution witness and Keccak endpoints. Only live instances are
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
mul256-proof CLAIMS.json OUTPUT_DIRECTORY --keccak
```

The output directory contains source program, statement, header, actual frames,
proof bytes and a report. `runtime` separately checks the compiled8→8 adapter
against supplied independent claims. `--keccak` additionally includes a genuine
Keccak-f call, exercising both distinguished relations and their shared opening.
These are small public correctness probes, rather than whole-message benchmarks.
Caches and proof artifacts are retained on disk in `.local/bitz/validation/`.

Actual committed batches1,3 and17 pass, including17→32 padding. Their proof
sizes are60801,63097 and69489 bytes. A three-product/one-Keccak proof also passes
at79937 bytes. The17 independent runtime cases pass through the native adapter.
False low/high product limbs reject inside the BitZ prover; corrupted proof
bytes, a changed public product and an incomplete native tile block reject in
verification. The probes include zero, maximal and independent random factors.

## Definition 4. Scalar users and precompile dependencies

This first integration slice adds the backend and adapter. Existing EVM scalar
product users are rewired in a separate reviewable change, preserving their
named helper signatures and zero-divisor/modulus/signed semantics. Reconstruction
must retain full-width carries and, for nonzero divisors, the remainder bound.
BitZ replaces integer products, not those surrounding conditions.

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
