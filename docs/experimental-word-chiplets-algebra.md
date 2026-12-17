# Proposed word chiplets: algebra and native relations

This is a design proposal for review. The added native predicates check the intended relations on ordinary `u64` values. They are not proof circuits or verifier implementations. Each eventual chiplet implementation must reduce its relation to authenticated openings of its input and result words.

## Words and fields

A stored word has 64 binary coordinates. The same coordinates encode an element of K = GF(2)[X]/(X⁶⁴ + X⁴ + X³ + X + 1). Integer addition and multiplication of words are different operations from addition and multiplication in K. Addition in K is XOR. A 256-bit EVM integer consists of four words, least significant word first.

Committed execution and operation-result data stays in words. The first public tiling forms component instances. A K-linear universal map produces chiplet input views, including copies, XORs, constants and multiplication by known elements of K. A second public tiling gathers those views into dense batches of the fixed chiplet families. Extracting bits, checking integer carries and narrowing values happens inside chiplet relations. It is not an unchecked operation of the K-linear map.

The proposed first set is eight families:

| Family | Exact relation | Committed result / relevant auxiliary data |
| --- | --- | --- |
| FieldMul64 | c = a·b in K | c |
| And64 | bit i of c equals bit i of a times bit i of b, for 0 ≤ i < 64 | c |
| Add64Chain | The derived-carry relation below, with public chain boundaries | Sum words; comparison result when requested; no carry-vector witness |
| NarrowMul | Integer c = a·b, with checked public operand widths | c; any local auxiliary witness required by the selected proof must be accounted for |
| WordTransform64 | Checked ranges/splits, funnel shifts and sign extension as specified below | Actual extracted/recombined results; no freely selected transformation mode |
| Permutation | Existing tuple/product relation over E, represented using two K words per E element | Existing product-tree boundary data |
| BigMul | Existing checked wide integer multiplication relation | Existing wide-product outputs and auxiliaries |
| Keccak | Existing distinguished Keccak permutation relation | Existing permutation trace / boundary data |

XOR, NOT, equality and concatenation with already established ranges use the K-linear layer. A Boolean selector can be constrained by t(t + 1) = 0 and combined with FieldMul64 to select words. SUB and unsigned comparison use the addition relation; they do not need independent chiplet families. Existing Boolean R1CS can be implemented inside a chiplet, rather than restoring a Boolean execution-state layout.

## Addition with derived carries

An Add64Chain row has four word views a, b, s and n. Define k = a XOR b XOR s and g = (a AND b) XOR ((a XOR b) AND k). The bits of k are incoming carries; the bits of g are outgoing carries. There is no independently supplied carry vector.

The equivalent formula g = ((a XOR k) AND (b XOR k)) XOR k uses just one Boolean product per bit. This is the same derived-carry identity used by the existing [bounded-add checker](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/dsl/mod.rs#L645-L669). A chiplet implementation should use that single-product form.

Every row requires low₆₃(g) = k >> 1. For a nonfinal limb it also requires bit₆₃(g) = bit₀(n), where n is the K-linear view a_next XOR b_next XOR s_next of the next limb's three words. Public layout data identifies the next limb. It cannot be chosen by the witness.

On the first limb, bit₀(k) equals a public initial carry, normally 0. On the last limb, the public overflow policy either discards bit₆₃(g) for modular arithmetic or binds it to the actual Boolean result n. The latter policy also checks n ∈ {0,1}. Interior limbs do not need a separately committed carry word or carry bit.

Why this is exact: at each position, the three bits a_i, b_i and k_i have sum-bit s_i by the definition of k. Their carry-out is the majority function a_i b_i + (a_i + b_i)k_i over GF(2). The row equations propagate this carry to the succeeding position. Induction over positions and public limb links yields ordinary integer addition, with precisely the selected initial and final carry conditions. The equations are quadratic in binary coordinates; they are not a single scalar quadratic equation in K-word variables.

SUB uses a + NOT(b) + 1. Its first carry is 1. For unsigned comparison a < b, the final carry of that subtraction is the complement of the comparison result. If the difference is not otherwise an output, its witness words must be accounted for; comparison is not free of intermediate result data.

Useful target theorem statements are:

* A well-linked nonempty Add64Chain satisfies its rows iff its result limbs represent the sum of the input integers and initial carry modulo 2^(64·length), with the requested final carry when it is bound.
* Every valid limb sum has exactly one derived carry vector k.
* Replacing an ADD or SUB circuit by its word-chain implementation preserves the exact result and comparison outputs and introduces no independently committed carry vector.

These statements are specifications here, not new Lean proofs.

## Narrow multiplication

The native narrow-multiplication oracle accepts widths p,q ≤ 32 and requires a < 2ᵖ, b < 2ᑫ and integer c = a·b. Consequently c < 2^(p+q) ≤ 2⁶⁴. The initial memory-expansion proof profile needs p = 21 and q = 22; its result occupies 43 bits. Supporting 32-bit operands in the oracle does not select a 32-by-32 proof circuit or justify paying its cost for the narrower profile. Further narrowing depends on the operation inventory and an exact reformulation of the memory formula.

Checking c = a·b using multiplication in K is incorrect. Integer multiplication carries and K multiplication is carryless followed by polynomial reduction. For example, K multiplication of 2⁶³ and 2 gives the element with binary value 27, while wrapping integer multiplication gives 0.

The proof implementation must be chosen explicitly. An RS64-assisted Boolean/GKR multiplication subprotocol may use local partial products and carry computation while exposing only authenticated word openings. If it instead needs committed auxiliary carry data, that data must be included in the committed chiplet witness and the cost report. The native multiplication predicate makes no claim that this proof has already been implemented or that all of its local work is one quadratic equation.

## Word transformations and range obligations

Range64(x,k) means that only the low k binary coordinates of x may be nonzero, for 0 ≤ k ≤ 64. A split at k produces low = x mod 2ᵏ and high = floor(x/2ᵏ). At k = 0, low is zero and high is x; at k = 64, low is x and high is zero.

Once Range64(low,k) and Range64(high,64−k) hold, reconstruction x = low + K(2ᵏ)·high is K-linear for 0 < k < 64: polynomial degrees stay below 64, so no field reduction occurs. Fixed splits can therefore use a linear equality and range checks. This does not make an arbitrary projection or shift a K-linear map.

A funnel-right shift of neighboring words low and high by r ∈ {0,…,63} returns low when r = 0, and (low >> r) OR (high << (64−r)) otherwise. Its amount is range-checked rather than masked. A corresponding left shift reverses neighboring roles and the amount. The component using this operation must also check that it selected the correct neighbors; this relation does not authenticate source selection by itself.

SignExtend(x,k) returns the low k bits of x with the upper bits filled by bit k−1, for 1 ≤ k ≤ 64. The empty k = 0 case returns zero. The width must be bounded rather than reduced modulo 64. EVM's full-word shift and SIGNEXTEND handling still need their checked high-limb and oversize cases outside a local 64-bit transformation.

## RS64 must distinguish the residual coefficient field

The existing [RS64 inner weights](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/verifier/rs64.rs#L126-L144) are a basis of E = GF(2¹²⁸) over GF(2). That injectivity argument applies to Boolean residuals. It does not apply to arbitrary K-valued residuals. The first two weights are 1 and u ∈ K. Nonzero residuals u and 1 cancel: 1·u + u·1 = 0. Reusing all 128 fixed weights for word residuals is therefore unsound.

For a scalar K-quadratic chiplet, a safe fixed inner weighting uses only a basis of E over K, for example {1,Y}; all remaining pack and row coordinates retain independent random equality weights. Thus a 64-instance RS interpolation pack remains possible, but at most two packs can be combined with fixed coefficients by this particular injectivity argument. Residuals already in E have no nontrivial fixed packing over E. Separate chiplets may choose different inner weighting rules according to their actual residual field.

And64 and Add64 have binary-coordinate equations. They need an explicit local reduction from those equations to K-word opening claims. Merely handing arbitrary bit-plane evaluations to the K-linear universal matrix does not provide such a binding. A chiplet lowering witness must include this word-opening boundary; a fast Boolean kernel alone is insufficient.

Transcript tuple-compression coefficients are generally in E. To keep the universal map K-linear and retain the existing challenge field, write every E coefficient as two K coordinates and produce two word images per compressed tuple. Do not replace the challenge with a single K element silently. Multiplication in the quadratic extension can use three K multiplications and K-linear combinations, so it does not require a new arithmetic family.

## Local Boolean-to-word opening bridge

For a chiplet image D indexed by Boolean word addresses u, let s_i = Σ_u eq(r,u) bit_i(D_u), for i < 64. The chiplet must bind all 64 slice claims before the ring-switch map is sampled. Use the pinned two-stage GF(2)-linear map Φ, with its sixteen independent E challenges, and define T = Σ_i X^i Φ(s_i). Additivity gives the exact identity T = Σ_u Φ(eq(r,u)) D_u. Its right side is K-linear in the image words and can therefore be pulled back through the public secondary tiling and universal K-linear matrix.

The public word functional has a compact expression. Write Φ(v) = Σ_(k<64) c_k v^(2^k). Its full-domain multilinear extension at t is q(t) = Σ_(k<64) c_k ∏_j (1 + r_j^(2^k) + t_j). This is a sum of 64 rank-one terms; it does not require a 64-times-larger execution table. When a live word vector is a strict prefix of its padded cube, a masked prefix functional must be used if absent coefficients are set to zero. The implementation includes that prefix evaluation explicitly.

The new bridge module retains these coefficients, uses the pinned `ring_target` and `ring_coefficients`, and mirrors the pinned native ring-switch Fiat–Shamir sampling sequence so that the structured functional is available to the matrix adjoint. A fixed-size nibble table applies Φ to weight values without sixteen field multiplications for every image word. The reference slice-fold helper holds 64 E scalars and reads words directly; it does not allocate a 64·N Boolean table.

If a chiplet batches ports before normalization, with s_i = Σ_(u,j) α_j eq(r,u) bit_i(D_(j,u)), its target is a sum of word functionals q_j(u) = Φ(α_j eq(r,u)). The scale must stay inside Φ; in general α_j Φ(eq(r,u)) is a different function. `WordFunctional` therefore has an explicit input scale. Its Frobenius coefficients are c_k α_j^(2^k), and both its Boolean-address weights and structured MLE evaluator use those coefficients.

This is an algebraic bridge, not a complete chiplet proof. The caller must establish the chiplet relation, bind the slice messages, use a fresh map after those messages and authenticate the resulting word functional. The existing ring-switch argument bounds a fixed nonzero slice discrepancy's escape probability by 2/|E|, before the commitment/opening factors. If multiple chiplets share a map, all of their slice messages must be fixed first. Their claims must be checked individually or combined with fresh independent batching challenges; deterministic aggregation can conceal opposite cross-chiplet discrepancies.

## Implemented local AND and addition reductions

The local And64 protocol uses RS64's six low coordinates for the bit position within a word. Its high coordinates index word invocations. The original input words are therefore already the required 64-bit packs: it does not transpose an N-word execution into a global 64·N field-value table. Each original residual on the 64 interpolation nodes is Boolean, so the existing 128 fixed inner weights remain valid for this chiplet. This is distinct from a scalar K-field multiplication chiplet, whose residual field requires the earlier correction.

The local prover reuses the existing RS64 message, field-fold and normalization kernels. It schedules batches of at most 128 words as parallel helper rows, with random high-block weights. Its high-coordinate cubic sumcheck uses the shared cubic kernel and folds its table in place. It sends the three terminal values, samples three port scales, and sends the 64 combined slice values. Directly checking their inner product with the RS64 interpolation weights replaces six additional low-coordinate rounds. A fresh ring-switch map then reduces them to three K-word functionals with the scales inside Φ.

The addition reduction shares that arithmetic front end. With k = a XOR b XOR sum, its transformed bit words are A = b XOR sum, B = a XOR sum and C = k XOR (k >> 1) XOR ((nextK AND 1) << 63). Their relation is A AND B = C. A modular final limb clears the top coordinate of all three transformed words, discarding only the final carry equation.

The closing addition normalization does not return an unchecked K-linear claim on C. It sends 64 raw slices for each of the original four ports. The verifier reconstructs the three transformed slice vectors from these raw slices, including the shift and mask, and checks each interpolation inner product against its corresponding terminal value. It also checks the required initial carry and the Boolean width of a bound final carry. For an initial carry of 1, the expected high-coordinate slice value uses the live-prefix selector, not the full padded cube. All 256 raw slices are transcript-bound before four fresh batching scales and the ring map are sampled. The resulting four functionals concern the original word ports only.

Each addition batch uses one public boundary configuration. First, interior and final limbs can be gathered into a small fixed collection of such batches. These are modes of the addition family; no opcode-specific chiplet family is introduced. The public matrix must still connect each continuing row's nextK view to its actual successor limb. The local proof does not invent or authenticate that program wiring.

Both local APIs return conditional word claims. Complete acceptance additionally requires the caller to authenticate their sum through the public word-transport matrix and commitment, with a shared transcript that binds the program and public layout. Native evaluation of the returned functional is a development control, not a replacement for that commitment proof.

## Native predicate validation

The new relation predicates were compiled against the frozen audited RCS library. An independent native-u128 carry computation checked 60,000 random additions of 1, 4 or 9 words with both initial carries. For every case the exact and modular relations accept, changing the initial or final carry rejects, and flipping a result bit rejects: 300,000 addition checks in total. Native geometry checks covered every width from 0 through 64, plus invalid widths and shifts. These are implementation sanity checks of the semantics oracles, not proof-system acceptance or a soundness proof.

For the local bridge, 540 direct dense-sum comparisons check the structured full-domain and ragged-prefix functional evaluations, both with and without an extension-field input scale, on cubes with 0 through 8 word-address coordinates. Direct slice folding agrees with the resulting word dot product, including two ports combined before applying Φ; changed slice and word values produce discrepancies, and invalid geometry rejects. A generated transcript also checks that the prover mirror, native adapter and pinned opaque `ring_switch` agree on the map, target, public weight MLE and next transcript item, with transcript exhaustion checked. These controls validate the bridge implementation; they do not replace the caller's word commitment proof.

The actual local AND transcript was checked at 13 counts spanning 1 through 8,193, including both sides of the 64- and 128-word boundaries and the parallel sumcheck chunk boundary. All valid transcripts close against their original word ports; 110 altered-product or transcript controls reject. Factoring its arithmetic front end for addition preserves all 13 valid proof streams byte for byte. The actual addition transcript accepts 54 independently generated cases across all nine public boundary modes, including ragged counts, and rejects 306 altered-result, carry, non-Boolean carry, initial-carry and transcript controls. These checks exercise the local protocols; full authenticated protocol checks belong to the integration harness.
