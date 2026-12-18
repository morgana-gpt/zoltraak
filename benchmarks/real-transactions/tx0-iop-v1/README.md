# Actual contract-message IOP profile

This profiles the accepted historical transaction-0 message on the original
897-component execution source with old single tiling and Rs64. It is the same
4,821-opcode message and exact proof stream as the
[complete-message gate](../tx0-message-v1/README.md), without an enclosing
signed-transaction or block-validity claim. The base execution fork remains
Osaka; this historical input is not an Osaka block-validation result.

Four native/Rayon workers, native CPU/PCLMUL compilation and a 24 GiB
address-space cap. One warmup is excluded from three untraced samples.
All five proofs, including the separately traced diagnostic, match the
already accepted 244,465-byte proof exactly and pass verification. Altered
public gas and altered commitment bytes are rejected. The attached process
exited 0 and was reaped; peak RSS was 2,535,944 KiB.

Untraced complete-proving samples were 631.95, 615.50 and 621.56 ms; the median
is **621.56 ms**, including commitment/PCS but excluding packing, witness
generation, key construction and verification. Median packing was 4.82 ms;
median verification was 184.73 ms. Key construction was a separate 18.99 s.

The separately traced proof took 622.13 ms. Its nonoverlapping wall-time
accounting is:

| Stage | Diagnostic ms |
| --- | ---: |
| Scatter and linear maps | 39.39 |
| Commitment | 13.09 |
| Wide-product reduction | 5.89 |
| Keccak rounds 11 through 1 | 20.98 |
| Common quadratic, bus and Keccak base | 319.15 |
| Universal contraction | 108.86 |
| Initial tiling | 17.42 |
| PCS opening, including ring switch | 56.66 |
| Other instrumented roots | 0.24 |
| Unspanned remainder | 40.44 |

The five reduction stages total **472.30 ms**. This subtotal excludes scatter,
commitment and PCS. The common stage includes the permutation product and
Keccak base, so it is not a Boolean-R1CS-only measurement. Ring switching is
nested in the PCS stage and is not added again. These diagnostic stage times
are not medians inferred from the untraced runs.

The source witness has 50,908,608 bits, 16,848,652 scalar Boolean row
evaluations and 317,118 retained row-packs, plus 1,189 Keccak permutations
and 71 wide products. [Detailed component geometry](../tx0-message-v1/active-components.csv)
shows the actual visit distribution. This single point does not establish
a cost function of bits and gates or resolve whole-block load balancing.

[Report](report.json) and [manifest](manifest.json) pin source, inputs, compiler,
accepted proof, limits and raw samples. Full span paths/fields remain in the
external HDD report. Reproduce with
[message_iop_profile_run.py](../message_iop_profile_run.py) in `original` mode
using the recorded frozen runtime, source, closed witness and reference proof.
