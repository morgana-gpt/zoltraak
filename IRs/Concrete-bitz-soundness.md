# Native full-product soundness budget

A single random-prime reduction does not inherit the binary backend's security
budget. This note accounts for the extra integer-fingerprinting error and the
fixed two-reduction policy. Its repeated-error bounds are interactive/private-
randomness bounds. They do not establish concrete125-bit Fiat–Shamir random-
oracle security. This is not an independent audit or a complete bound for the
surrounding WHIR, hash and recursion protocols.

## Definition 1. Shape and actual prime distribution

For L live products, let b=ceil(log₂ L), k=min(ceil(3(b+10)/5),24), s=b+10−k
and P=128−k. The supported b≤32 gives104≤P≤122. These are the actual
[pinned shape and prime-width rules](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/src/mul.rs#L16-L18).
The verifier repeats the same
[prime/outer-sumcheck/claim-batching reduction](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/src/mul.rs#L203-L225).

The upstream sampler chooses uniform odd P-bit candidates and stops at the first
accepted candidate, using a small-prime sieve and80 independent uniform
Miller–Rabin bases. Thus, except for composite acceptance, the accepted prime is
uniform among Mₚ=π(2ᴾ)−π(2ᴾ⁻¹) primes. It is not a uniform integer and is not a
biased next-prime search. See the actual
[sampler](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/transcript/src/challenge/prime.rs#L13-L48)
and [unbiased field challenges](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/transcript/src/challenge.rs#L53-L82).

A convenient conservative bound is Mₚ>2ᴾ⁻⁸ throughout104≤P≤122. Indeed,
Rosser–Schoenfeld's inequalities π(x)>x/ln x for x≥17 and
π(x)<1.25506x/ln x for x>1 give
Mₚ>2ᴾ⁻¹(2/P−1.25506/(P−1))/ln2. The coefficient relative to2ᴾ decreases over
this interval and is greater than1/256 even at P=122. The inequalities appear in
[Corollary1, equations3.5–3.6, page69](https://denisevellachemla.eu/Rosser-Schoenfeld-1962.pdf#page=6).
Consequently at least one in64 odd candidates is prime. Up to2¹⁶ candidates,
composite acceptance is at most2¹⁶·4⁻⁸⁰=2⁻¹⁴⁴; a longer search has probability
at most(63/64)⁶⁵⁵³⁶<2⁻¹⁴⁷⁷. This conservative argument does not depend on the
sampler comment's sharper one-in44 density estimate.

## Definition 2. One complete native reduction

Fix the committed products before drawing the prime. Choose any false row and
let Δ=a·b−c−2²⁵⁶d. Then0<|Δ|<2⁵¹². At most four distinct P-bit primes divide Δ:
five would have product at least2⁵⁽ᴾ⁻¹⁾≥2⁵¹⁵. Hence
ε_bad-prime≤4/Mₚ<2¹⁰⁻ᴾ. There is no extra factor L: to hide every false row, the
prime must divide this particular fixed false row too. Batch size enters through
P and the field protocols, rather than a union bound over rows.

For a good prime q≥2ᴾ⁻¹, the random equality-weighted residual has degree at most
b; the outer sumcheck has b cubic rounds; the three terminal claims use a degree2
batching polynomial. Their conservative combined error is(4b+2)/q. These terms
must be added to the bad-prime error, not multiplied by it.

The binary reduction also contributes an error. Its initial column batching has
degree s; its k product-tree layers have R=ks+k(k−1)/2 cubic rounds and k linear
child-mixing challenges. The final row-functional reduction adds k quadratic
rounds. Ignoring any beneficial grinding gives the conservative binary-specific
bound(s+3R+3k)/2¹²⁸. The actual
[GKR verifier](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/src/gkr.rs#L977-L1032)
uses the configured
[Bits100 policy](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/src/lib.rs#L20-L24);
that policy does not certify a whole protocol. At coefficient3 it requests zero
grinding, as follows from the actual
[security coefficient rule](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/common/src/security.rs#L12-L30).

Thus one complete reduction has the conservative added error
ε₁<2¹⁰⁻ᴾ+(4b+2)·2¹⁻ᴾ+(s+3R+3k)·2⁻¹²⁸+2⁻¹⁴⁴+2⁻¹⁴⁷⁷,
for private independent verifier challenges, before errors of the common
commitment/opening. Applying it to an adaptive Fiat–Shamir prover requires
separate random-oracle/grinding accounting; see Definition4 below.

|Live products|Padded b|P|−log₂ ε₁, conservative|
|---|---:|---:|---:|
|1|0|122|111.99|
|3|2|120|109.97|
|17|5|119|108.94|
|1024|10|116|105.89|
|2²⁰|20|110|99.79|
|2³⁰|30|104|93.69|
|At most2³²−1|32|104|93.67|

These are lower bounds from conservative error upper bounds, not empirical
failure rates or claims of matching attacks.

## Definition 3. Fixed two-reduction native proof format

One check is insufficient for a common125-bit target. The native verifier now
requires exactly two independently seeded complete reductions of the same
committed words, including both prime-field proofs, both binary GKR proofs and
both row-functional reductions. It derives both seeds after commitment and OOD
sampling, before either subproof. Both terminal queries receive independent
mixing weights in the existing shared opening. The commitment is not duplicated.

The native proof begins with the16-byte marker `Mul256-2check-v1`. This policy is
fixed by the verifier; the proof cannot select a count of one. Older one-check
Mul256 proofs are rejected. The16-word component frame,8→8 call signature,
physical component IDs and source program format are unchanged. The underlying
individual BitZ subproof remains its pinned v2 format. Active recursive/symbolic
verification remains explicitly unsupported.

For a fixed committed witness in an interactive execution with independent private
verifier randomness, both false checks must pass, so the private-reduction error
is bounded by ε₁², less than2⁻¹⁸⁷ at the largest supported shape. The common
linear batching/opening and WHIR errors remain additive; they are not squared.
The additional common query-batching challenge costs at most2⁻¹²⁸. A hypothetical
base bound exactly2⁻¹²⁵ plus2⁻¹²⁸ is about2^(−124.83), not literally2⁻¹²⁵.

## Definition 4. Concrete Fiat–Shamir scope remains open

The squared interactive bound must not be read as a squared computational work
factor for two Fiat–Shamir proofs. Both post-commitment seeds are fixed before
either subproof, so a prover cannot independently reselect the two fingerprint
primes by changing one subproof's messages. This usefully couples the bad-prime
choices. It does not couple every later challenge: each internal subtranscript
absorbs its own chosen sumcheck messages and terminal claims before drawing its
own field challenges.

In particular the current prime-field outer sumcheck and terminalρ batching use
direct Fq squeezes without an explicit proof-of-work/grinding boundary. See
[the outer-sumcheck verifier](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/spartan/src/sumcheck.rs#L63-L110),
[terminal claim absorption](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/spartan/src/sumcheck.rs#L220-L240),
and [ρ sampling](https://github.com/morgana-gpt/zoltraak/blob/c2cf93c8829de77b60182c1aa0b5a9424a9f6f7c/bitz/src/mul.rs#L220-L224).
The surrounding125-bit binary-backend grinding policy is not applied to these
prime-field messages. The separate `Bits100` setting described above concerns
the binary GKR rounds and does not amplify the prime-field transcript.

A prover may search for a favorable sumcheck/claim-batching challenge separately
inside each subtranscript. Two successful searches can therefore cost the sum
of their individual work factors, rather than their product. Even b=0 still has
an independently grindable degree2ρ claim-batching check; adding another such
subtranscript does not by itself turn a roughly q-scale search into q² work.
The actual sampled prime widths remain104…122 bits. Consequently this code and
the ε₁² interactive calculation alone do not establish concrete125-bit random-
oracle security for native integer products or the full EVM proof.

A concrete target requires a separately reviewed amplification/grinding/field
choice and Fiat–Shamir security analysis, with common PCS/mixing/hash budgets
included. No such protocol change or certification is implemented by this fix.
The executable verification results establish compatibility and correct
witness/receipt linkage; they are not empirical evidence of a125-bit bound.
