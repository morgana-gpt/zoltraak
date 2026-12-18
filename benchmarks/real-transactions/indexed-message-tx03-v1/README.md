# Complete actual transaction-3 admitted-message witness

All 11,426 host trace positions now close under the corrected guarded source.
The witness contains 30,390 component visits across 208 active definitions,
1,178,538 source words and zero open resource endpoints. Its allocator is
790→1,110, continuing the actual closed 0/1/2 prefix.

The existing bucket-3 division helper runs five times and the existing
256-bit MULMOD helper runs 27 times. The frontend now certifies that helper's
12-context/12-advice shape; the existing quotient reconstruction, remainder
bound, canonical integer-product calls and complete local checks remain in
force. No arithmetic relation, compiler or prover was changed.

[Summary](summary.json), [actual typed claim](claim.json) and
[manifest](manifest.json) record the exact inputs, source hashes and native
commands. Four workers and a 24 GiB cap were used. Both children exited 0 and
were reaped; peak generation RSS was 3,131,740 KiB. These are functional gates,
not timing benchmarks. Large frames/recipes remain outside Git.

This is a complete admitted-message witness, not a newly generated proof,
signed-transaction proof, fee transition or complete block validation.
