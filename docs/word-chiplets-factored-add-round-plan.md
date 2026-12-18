# Keep Add's cubic weights factored without changing its protocol

This is the proposed next implementation boundary after the exact-runtime ADD attribution. It changes private prover representation, not the verifier, proof key, packing direction, security/grinding or challenge order. The retained direct-word proofs must remain byte-identical.

For N = 2^20, the current local RS64 reduction leaves triples A_i,B_i,C_i and weight w(i) = inner[i mod 128]·eq(q_high,floor(i/128)). The first seven invocation coordinates have fixed weights; the remaining 13 have sampled equality factors. The [construction](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/word_chiplets/and64.rs#L185-L222) currently materializes w as a fourth field in every record.

The [fixed inner basis](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/verifier/rs64.rs#L134-L153) has inner[i+8j] = u^i Y^j. Its seven Boolean leaf pairs are [1,u], [1,u²], [1,u⁴], [1,Y], [1,Y²], [1,Y⁴], [1,Y⁸]. All 20 coordinates therefore have known affine factors ℓ_b(t) = a_b + (a_b+b_b)t: the low pairs above, then the high equality pairs [1+q_b,q_b]. Their product is exactly the multilinear extension of the existing weight table, because the factors use disjoint coordinates. No additive map is commuted through interpolation here.

Retain the RS64-folded triples rather than copy them into [weight,a,b,c] records. Maintain the public factor state and its accumulated scale S. Emit the same full cubic response, sample the same challenge and bind only the triples. Public weight factors update once per round. The existing low-seven/high-thirteen subdivision may be used internally for scheduling, but the ordered 20 transcript coordinates remain unchanged. Small/ragged counts retain their exact missing-zero siblings and original high selectors.

At one round, write the residual moment as H(t) = S·Σ_v W_remaining(v)·(A(t,v)B(t,v)+C(t,v)), a quadratic, and P(t) = ℓ(t)H(t), the required cubic. Its initial running claim is evaluate(RS64_message,zeta), generally nonzero. For ℓ(t) = l0+l1·t and H(t) = h0+h1·t+h2·t², the full coefficients are:

- p0 = l0 h0.
- p1 = l0 h1 + l1 h0.
- p2 = l0 h2 + l1 h1.
- p3 = l1 h2.

The current serializer can still omit only its existing reconstructible linear coefficient. If leaf1 = l0+l1 is nonzero, the running claim c = P(0)+P(1) gives h1 = (c+l1 h0)/leaf1+h2. Thus an internal Gruen computation can use the constant/quadratic residual moments and expand before batching/serialization. If leaf1 = 0, compute the remaining quadratic coefficient directly; do not divide by zero or assume that a random coordinate cannot be zero. No division by the accumulated scale S is necessary.

The bounded implementation should first remove the full weight column/copy while computing exact responses, then use the Gruen reconstruction where valid. Both steps are transcript-neutral and can be reviewed separately. Keep the existing implementation available for polynomial/byte comparison until checks pass.

Proposed deterministic payload reduction at N = 2^20: remove a separate 64 MiB cubic table and the copy of its 48 MiB data portion; the 16 MiB per-record weight column and its repeated field folds become public factor work. The existing folded triples are 48 MiB. Actual peak RSS and time savings must be measured; eliminated payloads alone are not peak-memory improvements.

Required controls include direct polynomial agreement on general E-valued triples, all Boolean-prefix sizes around 64/128, zero/one factor leaves, nonzero running claims, and retained complete direct-mode proof streams including false-result rejection. Only after these pass should the same warmed old-Rs64/direct-word fixture be rerun. This proposal does not remove normalization, fused M/T2 data generation or unexplained commitment-preparation work.
