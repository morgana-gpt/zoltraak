# Proposal: compose public T2 routing into the ring frontier, ending before M

This is a source-only protocol proposal. The measured skewed comparison takes 52.40 ms in the extra ring frontier and 27.80 ms in T2 rounds. It does not authorize deleting either relation or claim that fusion is faster. First split the current frontier's response, binding and materialization costs; a proof-neutral kernel improvement may be sufficient.

The current frontier stores borrowed inputs during preparation, folds packed bit slices for its first response, then materializes half-sized F128 coefficient/data tables during the first binding. The updated-map application is serial across words, while data folding is parallel. [Current packed response and first binding](https://github.com/morgana-gpt/zoltraak/blob/623141c128405953ca2c55425e9e1c872ea20022/src/word_chiplets/packed_frontier.rs#L161-L286).

## Exact tables and initial scalar claim

Fix the public counts and routing T2, after the base word commitment, full-E permutation challenges and all local proof/bridge claims. Let Y(c,j,v) be the canonical K-word image table: component c, declared image row j and local visit v. Used rows and live visit prefixes have their actual values; every other canonical position is zero. Y is ultimately bound to Mγ(T1 W) plus its masked affine constants, exactly as in the existing matrix/T1 stages.

Each independently bound local claim contributes an outer scalar bℓ, a dense chiplet port Dℓ, and a public weight qℓ(u). A ring weight is qℓ(u) = Σᵢ aℓ,ᵢ eq(rℓ,u)^(2ⁱ), where aℓ,ᵢ already includes the input scale inside Φ. An ordinary native weight is eq(rℓ,u), with its scale outside. The current local target is t = Σℓ bℓ Σᵤ qℓ(u) Dℓ(u). Any fresh combination of independent native and ring aggregate targets is sampled only after those targets and their terms are bound.

Define the Boolean canonical coefficient table Q = T2ᵀ q, including the outer scales and only the public routing. Then the same scalar claim is t = Σc,j,v Q(c,j,v) Y(c,j,v). This composition stops before M and T1. It does not construct additive PCS maps for source columns.

## Public off-cube coefficient evaluation

A T2 tile has component c, canonical row j, local visit base a, dense port offset b and size 2ᵈ. For a ring term routed through that tile, set h = eq(rℓ[d..], b/2ᵈ). At a canonical field point z = (zv,zj,zc), its contribution to the MLE of Q is:

bℓ · eq(zc,c) · eq(zj,j) · eq(zv[d..],a/2ᵈ) · Σᵢ aℓ,ᵢ h^(2ⁱ) Πk<d (1 + rℓ,k^(2ⁱ) + zv,k).

Sum that expression over the public matching tiles and local terms. The ordinary-term contribution uses the ordinary equality kernel. All dense high zero selectors remain in h, inside the additive input scale. Canonical component/row/high-visit selectors lie on disjoint axes and stay outside. The formula is the MLE of the Boolean routed table; evaluating Φ(eq(rℓ,zv)) off cube would be incorrect.

Identical kernel prefixes may be shared during public evaluation, but arbitrary tile/source points cannot simply be merged. In the exact fixture there are two local family points and tile sizes 2¹⁷, 2¹⁶, 2⁹, 2² and 1; row/port selectors and high offset factors still differ. Public-plan work remains explicit. There is no witness-size hint and no claim of logarithmic cost independent of the public key.

## Proposed transcript and handoff

1. Bind a distinct fused-transport mode in the public program context before W is committed. Keep the existing composed and staged formats available.
2. Run the unchanged base commitment/OOD, full-E permutation and local arithmetic/bridge checks. Retain whole local claims and their independently bound targets. Do not split a mixed target without additional binding.
3. After all original targets/terms are fixed, sample the transport combination, including any independent ordinary native aggregate. Form t and the public Boolean table definition Q.
4. Run one full-polynomial quadratic sumcheck over canonical visit, row and component coordinates for Σ Q·Y = t. The degree is at most two per bound coordinate because the integrand is the product of the two multilinear table extensions, not an incorrectly commuted Φ expression.
5. At its terminal canonical point z, the prover binds y = Ỹ(z). The verifier computes Q̃(z) itself and checks the terminal running claim equals Q̃(z)·y.
6. Pass the single canonical image evaluation (z,y) into the unchanged affine/matrix stage, then T1 and the ordinary PCS opening. Keep the affine live masks and both K lanes for permutation terms. The matrix and primary tiling are not omitted.

The existing staged reader already exposes the required image-to-M handoff. [Current terminal T2, matrix and T1 checks](https://github.com/morgana-gpt/zoltraak/blob/623141c128405953ca2c55425e9e1c872ea20022/src/word_chiplets/staged.rs#L420-L447).

The intended soundness obligation is exact preservation of the original local scalar under the public T2 bijection on used rows/live visits, followed by a degree-two reduction to a canonical image query whose value is authenticated by the remaining M/T1/PCS proof. An adversarial terminal image value must not be accepted merely because it fits the transport sumcheck. The base W commitment predates the local challenges; Mγ is the authenticated post-challenge paired-K instantiation of a pre-bound template.

## Prover representation and practical risk

Do not allocate a component × maximum-visits × maximum-rows rectangle. Reuse the existing canonical row views: each stores only its live prefix and public dense segments. A routed ring piece carries its public interval, source point prefix, high factor and additive map. Fixed-address sibling pieces that overlap after binding must read the same globally folded row witness, as in the current implicit tiling kernel. One independent folded witness per original piece would be incorrect.

The first response can use packed K words. After the first binding, a bounded first implementation may keep one F128 weight and data prefix per canonical row, then fold visit coordinates before the small row/component tables. The total live words match the existing 2,097,154-word image table, rather than 257 times the maximum visit count.

Fusion is not free: the current frontier builds only eight updated maps in this fixture, while routed pieces can require many different high-factor maps. Creating a full 128-basis/nibble map per tile/port may move substantial cost into setup. This must be measured; it is not justified to replace the two existing passes based on round count alone.

The smallest next boundary is therefore diagnostic-only: split grouping, first packed response, first-bind map/prefix preparation, serial weight application, data materialization, later responses/binds and terminal batching. If the serial map pass dominates, parallelize it with exact odd-prefix/zero behavior and retained proof-byte equality before changing the protocol. The fused mode remains a reviewed alternative only after that evidence.
