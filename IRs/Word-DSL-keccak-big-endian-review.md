# Big-endian Keccak interface review

A separate big-endian word specialization can eliminate the sponge's explicit
byte-swap constraints. It must change the donor's word packing at both ends,
not merely transform its final extension-field values. This is a design
review; no backend implementation, proof or timing is claimed here.

## Word meaning and the obstruction

Let ρ reverse the eight bytes of a 64-bit word and π(z)=z XOR 56. Then
bit_z(ρ(x))=bit_π(z)(x). The proposed BE relation on the same 75 word ports is
I_B=ρ(I_L), M_B=ρ(F₀…₁₁(I_L)), O_B=ρ(F₀…₂₃(I_L)), with ρ applied separately
to each of the 25 lanes. Lane order remains x+5y. Native Keccak rounds,
rotations and round constants stay little-endian.

Byte reversal is F₂-linear but not K-linear. For example ρ(X⁸)=X⁴⁸, while
X⁸·ρ(1)=X⁶⁴=0x1b. Therefore an arbitrary extension-weighted native word
opening cannot be byte-swapped afterward or transposed as an ordinary
K-linear weight. The main matrix remains K-linear.

## Preferred donor specialization

Keep the existing LE API and transcript path exact. Add a separate publicly
keyed word order for BE, never a witness-derived flag. The changes are:

1. Store the exposed input/midpoint/output words in BE form. Native witness
   construction converts each input lane with ρ before running the existing
   round code. It computes the same native rounds as before.
2. Project the 25 exposed output lanes as BE words before extension-field
   weighting. The first native GKR claim uses fixed basis weight X^π(z)
   for native bit z, rather than X^z. This exactly packs the native bits
   into their exposed BE words; it does not require ρ to commute with a
   field-weighted evaluation.
3. The committed midpoint word opening folds the raw BE word stack.
   Its scalar coefficient is the first-claim weight at native z=56,
   since π(56)=0. The pinned implementation currently takes z=0 in
   [prover word weights](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/keccak_gkr/src/open.rs#L210-L244)
   and in the
   [verifier's word check](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/verifier/src/keccak.rs#L282-L306).
   Leaving that coefficient unchanged would be incorrect.
4. At the final input/midpoint bit opening, return raw BE slices
   s_B[i]=s_native[π(i)]. The final native weight row is relabelled by
   the same π before its dot product. The short opening sumchecks retain
   the same instance/slot geometry. Spare committed columns already in
   raw BE representation must not be swapped a second time.

The [pinned initial word claim](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/verifier/src/keccak.rs#L260-L279)
changes its basis, but all twelve GKR round reductions continue to operate
on native bit positions and arbitrary field weights. The fixed basis is
still F₂-independent. This adds no new Boolean Keccak circuit and needs no
extra vector of 64 proof scalars.

The donor's word endpoint and output projections are now K-linear in the
exposed BE words; its bit endpoint is already in raw BE order. Thus the
existing RingMap and word-functional bridge apply directly. Do not apply
another byte reversal to its map coefficients or to the global matrix.
All 75 ports participate, including the otherwise hidden midpoint group.
The new operation has the same 25 inputs, 25 named outputs, 25 hidden
midpoint words and 75 image words.

## Padding and transcript corrections

The native padding instance remains input zero. Its exposed midpoint and
output constants become ρ(M₀) and ρ(O₀). The live-prefix correction must use
these BE constants for the midpoint word opening, midpoint bit slices and
25 output projections. The instance/slot equality weights are unchanged.
The current three correction sites are in
[adapter normalization](https://github.com/morgana-gpt/zoltraak/blob/6dfe433b9f3f06017212e1c15533e3b6a97a2ac4/src/word_chiplets/keccak.rs#L187-L234).

Phi is sampled only after the BE slice endpoint has been bound. Its input
scale stays inside Phi, as in the existing bridge. There is no attempt to
move a byte reversal across arbitrary extension multipliers. The native
GKR messages change for BE, but message counts, twelve-round depth and
opening dimensions remain the same. The unchanged LE path must retain its
old program keys and proof bytes under an extended backend.

A fallback with no donor change is possible: run the native LE donor, send
64 additional combined slice claims for its word/output endpoints, check
their native word packing, then ring-switch their byte-reordered slices.
The old bit endpoint must be independently batched only after that new
vector is fixed, to prevent correlated cancellation. This costs at least
1,024 proof bytes per BE family proof and another normalization step.
The ordered donor basis avoids that extra layer and is the preferred path.

## Actual BE tail mask

The existing Mask64 LeftRetained(8u), 0≤u≤7, produces
L=lowMask(64−8u), including MAX at u=0. Therefore H=MAX XOR L is the high
8u-byte-bit prefix mask as an affine view. This matches the actual
[mask conventions](https://github.com/morgana-gpt/zoltraak/blob/6dfe433b9f3f06017212e1c15533e3b6a97a2ac4/src/word_chiplets/mask64.rs#L16-L24).

The BE 0x01 boundary bit is
P(u)=X^(−8)·(X⁶⁴ XOR (X+1)·H), where X⁶⁴ is the field constant 0x1b.
For the checked one-hot boundary flag p_i, commit only t_i=p_i·H. Set
M_i=MAX·f_i XOR t_i and pad_i=X⁵⁶·p_i XOR X^(−8)(X+1)·t_i.
The padded lane is (d_i AND M_i) XOR pad_i; the final rate lane also xors
0x80. This uses the same single boundary mask and one product per variable
lane as the LE proposal. It introduces no committed power or extra mask.
The separate lane-prefix mask lowMask(j) is still used for the full-lane
flags, and the address funnel has its own existing shared mask.

At u=0, H=0 and P=2^56, the first byte's 0x01 bit. At u=7, P=1 and the
last byte's final 0x80 becomes 0x81. An exact 32/64-byte tail puts 2^56 in
the next lane without a source read. A zero-data padding block has lane 0
=2^56 and lane 16=0x80. Full 136-byte and 137-byte boundary handling and
whole inactive source tuples retain the prior reviewed rules.

## Program state and image savings

The sponge's carried lanes are BE throughout. A raw big-endian RAM window
xors directly into BE state before KeccakFBE. The EVM digest's limb i is
BE output lane 3−i, a lane selection only. This removes 51 input-swap
primary words/153 images per full block, plus twelve digest-swap words/
thirty-six images at each final block. No midpoint words are removed.

The revised algebraic core counts use the same exclusions as the
[previous sponge ledger](Word-DSL-sha3-sponge-plan.md#core-cost-ledger-and-source-count):

| Core | LE + explicit swaps, words/images | BE, words/images | Savings, words/images |
| --- | ---: | ---: | ---: |
| full, q=0..2 | 182 / 335 | 131 / 182 | 51 / 153 |
| full, q=3 maximum | 186 / 335 | 135 / 182 | 51 / 153 |
| tail 1..32 | 133 / 222 | 109 / 150 | 24 / 72 |
| tail 33..64 | 157 / 282 | 121 / 174 | 36 / 108 |
| tail 65..135, q=0..2 | 224 / 459 | 161 / 270 | 63 / 189 |
| tail 65..135, q=3 maximum | 228 / 459 | 165 / 270 | 63 / 189 |
| zero-data padding tail | 87 / 111 | 75 / 75 | 12 / 36 |

For a nonempty message with b full blocks, primary savings are 51b plus
3N+12 for a nonempty tail of bucket width N, or plus twelve for a zero-data
tail. Image savings are 153b+9N+36, or 153b+36. For length 136 this is
63 primary words/189 images; for 137 it is 75/225. A full-block saving is
408 bytes of live primary payload and 1,224 bytes of live arithmetic image
payload before padding. These are structural savings, not timing results.

## Separate dense families and public ownership

A separately keyed KeccakFBE operation/family is the simplest first
implementation. Arithmetic chiplet ID 18 is free in the audited current
registry; preserved LE Keccak is arithmetic ID 17. BE registration must be
conditional so old programs without BE retain the exact old key/stream.
No runtime endian port is added.

Separate families are not mathematically necessary, but merging different
word orders into one native batch needs public per-record layout selectors
and grouped endpoint reductions. A scalar projection mixing LE/BE records
cannot be converted by one uniform byte permutation. That extension is not
required by this proposal.

For live count k>0 the current local Keccak padded count is
P(k)=max(512,nextPowerOfTwo(k)); P(0)=0 because the empty family is skipped.
Separate cost is P(k_LE)+P(k_BE), rather than P(k_LE+k_BE). Examples:

| LE / BE live | Separate padded | Joint padded |
| --- | ---: | ---: |
| 0 / 1,000 | 1,024 | 1,024 |
| 1 / 1 | 1,024 | 512 |
| 1 / 513 | 1,536 | 1,024 |
| 512 / 512 | 1,024 | 1,024 |
| 513 / 513 | 2,048 | 2,048 |
| 4,096 / 1 | 4,608 | 8,192 |

There can be up to twice the padded native work for mixed small families;
power-of-two boundaries can also favor separate batches. A BE-only sponge
workload pays no extra local LE proof merely because an unused LE helper is
in the source directory. Both local compute and transport must be measured
after complete controls; the source savings do not by themselves prove a
net timing improvement for mixed tiny batches.

Resource channel 118 is reserved for the BE-only sponge cursor, preserving
legacy LE cursor 33. Resource 117 is the ten-word PendingSha3 record.
Request 32 and EVM-digest completion 34 are unchanged. These resource tags
are separate namespaces from arithmetic IDs 17/18. Typed cursor ownership
prevents a native-LE and BE sponge state from being interchanged mid-loop.

## Required implementation gates

Before adoption, check the new basis and pivot identities, raw BE terminal
slices, zero-padding corrections and ragged/511/512/513 counts. Prove actual
BE invocations with all three port groups, fresh midpoint/input/output and
order-key forgeries, and no extra public LE word oracle. Existing LE-only
proof streams must be byte-identical with the extended backend, including
unrelated permutation-side ID 17 checks. Then connect the actual BE sponge
caller and the reviewed 0/135/136/137, paid-extent and completion controls.
No new Keccak Boolean circuit or bit-affine main matrix is authorized.
