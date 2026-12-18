# Actual final verification under the corrected guarded key

The separate fixed-policy consumer accepted the actual 0+1 admitted-message
aggregate proof and rejected the same proof after changing public unused gas.
It uses only public claims/counts/header/proof, fixed source/worker hashes and
the expected program ID. No witness frames, prover or producer acceptance
flag are inputs.

[Result](verification.json) and [manifest](manifest.json) pin the complete
source/runtime/input/output/executable identity. Both attached children exited
0 and were reaped. The captured executable SHA256 is
`b540a0f0d6fed0c1466d3af6d19d2a3f17c151b2d142ffa2c477a50ca0daf93a`.

This gate has zero native receipts. The consumer can bind typed native rows,
but independently checking their cryptography remains mandatory. Forward
fees/prepayment, signatures, receipts/withdrawals/header checks and full-block
coverage are outside this message-proof decision.
