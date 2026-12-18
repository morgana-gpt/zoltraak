# Specialized Keccak-f local adapter

This adapter proves the 75-word relation M = round0..11(I), O = round12..23(M), with port order I[25], M[25], O[25]. It reuses the pinned specialized Keccak GKR protocol on the parent transcript and authenticates every returned claim through the existing word transport. It adds no circuit, independent commitment or donor PCS invocation. The local contract concerns Keccak-f[1600], not sponge padding, byte absorption or an EVM SHA3 opcode by itself.

## Public shape and logical donor table

For live count 1 ≤ N ≤ 2^20, use depth 12 and D = 2^max(9,ceil_log2(N)). Donor slots are 0..24 for I and 25..49 for M; slots 50..63 are zero. The private logical table C has 64D K words:

- For i < N, C(l,i) = I_l(i) and C(25+l,i) = M_l(i).
- For N ≤ i < D, C(l,i) = 0 and C(25+l,i) = M0_l, where (M0,O0) is the fixed zero-input half/full permutation.
- Spare slots are literal zero for every instance.

The global chiplet ports instead have zero outside N. The known midpoint/output padding therefore needs explicit correction; it cannot be hidden in global zero padding. The public adapter count ceiling is checked before allocation. N = 0 returns an empty claim without running the donor.

The donor's [Shape](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/keccak_gkr/src/witness.rs#L31-L99) supplies the exact geometry. [from_committed](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/keccak_gkr/src/witness.rs#L418-L448) rebuilds its cached rounds from input columns. Midpoint advice is still bound through both returned openings; it is not trusted because it was copied into C.

## Transcript and corrections

1. Global W, including all original midpoint/output advice, is committed by WordSession first. The program key binds the public signature/counts/layout. The specialized signature is registered only if a public source invokes it, so programs without Keccak retain their old keys and proof bytes.
2. Grind by grinding_bits(log2 D), then sample the instance point r, matching the pinned donor's standalone instance schedule. Send 25 final-output evaluations Y_l over the donor-padded batch. The prover computes Y_l from the original output port plus pad(r)·O0_l, where pad(p) = Σ_{N≤i<D} eq(p,i).
3. Feed r,Y to public Witness::prove on the same ProverState. The verifier invokes verify_keccak with depth 12. Retain every donor layer/normalization grind. Do not invoke its commitment or into_pcs_claims helper.
4. The donor returns a word endpoint (p_w,s_w,v_w) and 64 slice endpoints (p_b,s_b,t_z), where each full point consists of log2 D instance coordinates followed by six slot coordinates. All these values are already transcript-bound by the donor protocol.
5. Only after all final/word/slice values are fixed, sample the existing Phi map and independent local weights a_l (25), b_w and b_b. The Phi map retains its existing batching grind.

Correct the claims to the global zero-padded ports:

- y_l = Y_l + pad(r)·O0_l.
- v = v_w + pad(p_w)·Σ_l eq(s_w,25+l)·M0_l.
- u_z = t_z + pad(p_b)·Σ_l eq(s_b,25+l)·bit_z(M0_l).

The whole local target is T = Σ_l a_l y_l + b_w v + b_b Σ_z X^z Phi(u_z). Its terms are:

- 25 ordinary output terms on ports 50+l, point r, scale a_l.
- 50 ordinary word-endpoint terms on ports j < 50, point p_w, scale b_w·eq(s_w,j).
- 50 additive input-endpoint terms on ports j < 50, point p_b, outer scale b_b and Phi input scale eq(s_b,j).

The midpoint padding subtraction inside the raw slices is equivalent to Σ_l M0_l·Phi(eq(s_b,25+l)·pad(p_b)). The slot and padding scales must stay inside Phi. No off-cube identity Phi(eq(p,z)) = MLE_z(Phi(eq(p,Boolean address))) is assumed.

The 125 returned terms have explicit physical port indices, including repeated 0..49. They form one whole mixed local target. The native-bypass mode must retain the entire Keccak claim in its frontier because it contains additive terms; it must not split out the 75 ordinary terms from that target.

## Integration and bounds

Expose KeccakWordClaims { count, target, terms: Vec<ImageTerm> } and mirrored prove/read methods. Shape/port/count guards reject before donor assertions or allocation. Shared endpoint normalization validates exact point/slice dimensions and requires the depth-12 word endpoint. Existing dense, factored and staged closing paths consume the same mathematical claim; dense weights and Frobenius expansion are compatibility paths rather than new specialized Keccak circuits.

The logical donor stack costs 512D bytes and cached rounds approximately 5,000D bytes, before donor scratch or global transport. Keep that resource cost explicit; min512 vectorization does not imply efficient single-call batches. Public prefix/padding weights are computed in O(log D), without enumerating the verifier's instance domain. Public tiling/matrix descriptors still require their existing traversal; a constant local claim interface alone does not establish logarithmic verification for arbitrary programs.

Complete checks must include N = 0, 1, an odd prefix, 511, 512 and 513; wrong input/midpoint/output advice; changed padding/slot corrections; nonunit affine maps; paired resource receipts; and old-program byte compatibility. In particular, N = 513 exercises a partially live second 512-instance block, while N = 1 exercises donor nonzero padding even though global port padding is zero. No performance claim follows until complete authenticated proofs pass.
