# Distinguished Keccak adapter for the raw-word single-tiling backend

This is a source/design proposal. It adds the missing LE and BE accelerator
obligations to the new mixed-component backend; it is not implemented or
benchmarked. The current compiler continues to reject these operations. No
Keccak Boolean circuit, cryptographic primitive, source schema or existing
T2 proof format changes are proposed.

## Existing contracts

Each canonical Keccak operation already has 75 word ports, in the exact order
`[input lanes 0..24, hidden midpoint lanes 0..24, output lanes 0..24]`.
Inputs may be arbitrary public K-affine views of a source frame. The 25
midpoint words are compiler-owned original-frame auxiliaries and the 25
outputs are named original-frame results. A midpoint is the state after
12 rounds, and the output is the state after 24 rounds. LE and BE are distinct
public operations, not witness flags. See the
[source operations](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/dsl/word.rs#L168-L177)
and [75-port assembly](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/dsl/word.rs#L1057-L1064).

The accepted `word_chiplets::keccak` and `keccak_be` protocols already prove
this relation without a separate donor commitment or PCS opening. Their
`prove`/`read` functions return a count, a target and transparent word
functionals on all 75 ports. They expose 75 ordinary point terms and 50
additive-map terms after normalizing the donor's input/midpoint/output claims.
The BE specialization changes the donor basis; the global matrix remains
K-linear. See the
[LE endpoint normalization](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/word_chiplets/keccak.rs#L172-L240)
and [BE verifier entry](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/word_chiplets/keccak_be.rs#L243-L287).

## Compiler and prepared-key handoff

The proposed prepared local object contains the existing regular mixed rows,
the original/backend word permutation, and a separate list of outstanding
accelerator obligations:

```text
KeccakObligation {
    source_call_index,
    word_order: LittleEndian | BigEndianBytes,
    ports: [AffineWord; 75]  // K coefficients, BACKEND raw-word columns
}
```

All coefficients and constants in these port maps belong to K, embedded in E.
Neither the local R1CS bit-column numbering nor the old transposed-instance
packing is used here. Each source word, including all 25 hidden midpoints,
still occurs once in the raw primary frame. This adapter adds no primary
words and no Boolean R1CS rows for Keccak. The other operations in the same
source keep their actual mixed local constraints.

The prepared object must not itself expose a standalone prover that can
ignore its accelerator list. In particular, existing `single_local::lower`
and `StockMixedProgram::new` must keep rejecting accelerators. A shared
prepared-source/packet builder may be factored out for the raw backend, but
the stock wrapper must explicitly require an empty accelerator list. The raw
program consumes every listed obligation and binds its exact order, maps,
source count and word-order tag in the program/statement context. There is
no permissive fallback to an empty local relation.

## Explicit accelerator-only routing

For each public order, route just its Keccak calls to one dense accelerator
batch. A public route record contains source component, source call index,
visit start, visit log and dense accelerator offset. Use the existing aligned
dyadic rule: partition each source's live visits into aligned powers of two,
sort those blocks by decreasing size and fixed public source/call order, and
assign consecutive aligned dense offsets. Counts determine the route; the
prover cannot choose another call set or omit an invocation. This rule is
already implemented by the
[dyadic layout](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/word_chiplets/dyadic.rs#L39-L117).

This is explicitly a gather for the distinguished accelerator. It is not a
second regular-arithmetic tiling: FieldMul, AND, AddCarry, Mask, NarrowMul and
CodeByte stay inside their source component and are never gathered here.
Only the 75 Keccak affine views enter the gather. No gathered image is
committed independently. If reusing `WordLayout`, restrict its registry and
invocations to LE/BE Keccak and check that its primary word layout is exactly
the raw program's already-derived layout, including the public wrapper and
all backend-only compiler words.

The raw closure handoff is a corrected target plus ordinary scaled equality
terms, with every point having exactly L coordinates, where
L = ceil(log₂(max(1, raw_primary_word_count))). This is the **logical** raw
word domain, not the PCS minimum-padded domain. Higher zero selectors are
added only when the final ordinary word evaluation is lifted to the PCS.
The descriptor can be represented as:

```text
RawAcceleratorClaim {
    word_order,
    live_count,
    target,             // local target plus public affine constant
    points: Vec<{ point: Vec<E>, scale: E }>
}
```

LE and BE retain separate batches and public family keys 17 and 18. Each
live family has count N <= 2²⁰ and donor size n = max(512,nextPow2(N)). Zero
count emits no local GKR proof. Excess counts initially reject explicitly;
public chunking would be a separate later capacity extension. The two batch
minima and padding costs remain separate. Reuse the accepted donor's padding
normalization: padded zero input has nonzero fixed midpoint/output, and those
corrections must be removed before pulling claims back to actual source words.

## Binding the accelerator to the same commitment

Let Dₚᵢ = aₚᵢ + Σⱼ Mₚᵢⱼ Wⱼ denote port p of accelerator invocation i as a
view of the raw committed words W. After the local proof, its accepted word
claim has the form tₖ = Σₚ,ᵢ qₚᵢ Dₚᵢ. The public transpose computes
κₖ = Σₚ,ᵢ qₚᵢ aₚᵢ and Rₖ,ⱼ = Σₚ,ᵢ qₚᵢ Mₚᵢⱼ, hence
Σⱼ Rₖ,ⱼ Wⱼ = tₖ + κₖ. Only live source invocations contribute.

Both point and additive-map terms must be pulled back. The existing
[factored pullback](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/word_chiplets/factored.rs#L145-L267)
already handles aligned source selectors, constants and arbitrary K
coefficients. It keeps the selector **inside** the additive map. Applying an
additive map to an off-cube equality evaluation is not the same as evaluating
the MLE of its Boolean table. Likewise, fresh E batching weights cannot be
moved through a merely GF(2)-linear map as though it were E-linear.

A minimal first implementation can expand each additive map into its at most
64 Frobenius point terms using the accepted
[`rank1_terms` implementation](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/word_chiplets/keccak.rs#L87-L122).
This produces at most 3,275 point terms per live family before route/view
expansion and zero/duplicate combination. The public route then maps them to
ordinary point pieces on the existing raw word table. This is a finite
correctness implementation, not an efficiency claim. Keeping additive terms
structured is possible later, but is not required to add this coverage.

The proposed shared schedule is commitment/OOD, regular mixed local proof,
native matrix contraction, mandatory LE/BE local accelerator proofs, fresh
family batching, native-word primary sumcheck, regular Boolean contraction/
bit-primary sumcheck if present, then the existing shared PCS opening.
The raw backend's ordinary native contraction already supplies a target tₙ
and transparent weight Rₙ. After tₙ and both accelerator targets are fixed,
sample independent batching weights βₖ. Its existing native-word primary
sumcheck can then check the single combined relation
Σⱼ (Rₙ,ⱼ + Σₖ βₖ Rₖ,ⱼ) Wⱼ = tₙ + Σₖ βₖ(tₖ + κₖ).
This needs no extra commitment, PCS gadget or global sumcheck. The regular
Boolean contraction still has its own bit view and ring switch; native F64
quadratics remain word-native. The accelerator's own local donor bit-to-word
bridge is retained as part of that distinguished protocol.

## State and workspace accounting

The 18 presently rejected source bodies each contain exactly one Keccak
operation: one LE helper and 17 BE sponge conformations. Planned primary
word counts are unchanged by this adapter:

| Source family | Existing primary words | Adapter-added primary words |
| --- | ---: | ---: |
| LE permutation helper | 75 | 0 |
| BE full block, alignments 0/1/2; alignment 3 | 157; 175 | 0 |
| BE tail 1..32 bytes | 137 | 0 |
| BE tail 33..64 bytes | 152 | 0 |
| BE tail 65..135 bytes, alignments 0/1/2; alignment 3 | 209; 227 | 0 |
| BE zero-data tail | 82 | 0 |

These are source frames, not padded PCS allocation sizes. Other existing
backend expansions, such as a CodeByte or NarrowMul in a future caller, still
apply separately; this adapter neither duplicates nor removes them.

A straightforward reuse of the dyadic materializer allocates 75·P u64 words
for accelerator ports, where P = nextPow2(max(N,1)): 600·P bytes of uncommitted
workspace per family. The accepted donor additionally constructs its 64-slot
input/midpoint table at size n, costing 512·n bytes, plus its existing internal
trace/proof workspace. These are real accelerator-only temporary costs, not
new committed execution state. They must be reported in any later measurement.

## Why not outline to the old `Relation::Keccak` immediately?

The legacy relation requires its exact canonical 50-word callable frame:
output lanes then input lanes, with an ordinary input/output call receipt.
That ABI is enforced, not an arbitrary local relation with extra ports. See
the [canonical helper](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/programs/keccak.rs#L1-L18)
and [shape check](https://github.com/morgana-gpt/zoltraak/blob/e39f5e325d4680e8275708228ce7bc9cb698f7c3/src/description.rs#L208-L214).

Naively retaining the canonical source frame and adding an outlined helper
duplicates 50 lane carriers per invocation. The old packer also computes and
commits 25 helper midpoint lanes outside that supplied 50-word frame. Counting
both gives 75 additional committed lane-word equivalents before padding, unless
one implements explicit sharing with the original midpoint columns. Its
50-word call receipt alone does not bind the source's 25 original hidden
midpoints. Sharing those columns would itself require a new endpoint/packing
adapter. BE additionally needs a correct byte-order bridge; byte reversal is
GF(2)-linear, not a K-affine scalar map. Dropping the original midpoint
obligation or inserting a host equality check is not a valid solution.

Reusing the accepted 75-port local protocols addresses all three issues
directly and leaves the legacy canonical helper and all existing proof streams
unchanged.

## Required gate before claiming coverage

1. Check the accelerator-only route and transpose against independent direct
   summation for non-power-of-two/mixed/zero source counts, nonunit coefficients,
   constants, every port group and both public word orders. The route's primary
   layout must agree exactly with the raw program's layout.
2. Generate complete raw-word proofs with both accelerator families and real
   regular Boolean/native consumers. Independently alter input, hidden midpoint
   and output words; alter order/count/route/affine maps; reject truncation and
   trailing data. No unsafe stock-wrapper success is permitted.
3. Reuse the actual SHA3/request/sponge/digest-consumer/STOP and loader-to-sponge
   fixtures. Keep their existing RAM/input/declaration authority explicit.
4. Require verifier-only compilation and preserve the no-accelerator raw-mode
   streams plus the accepted T2/LE/BE/side-17 streams. No performance comparison
   is part of this coverage gate.
