# Real tx0 message under the guarded Shanghai key

The complete actual tx0 admitted message also passes under the guarded
898-component source, including a new accepted old-single-tiling/Rs64 proof.
The appended ECRECOVER worker remains unused for this transaction. This
checks the specified restricted Shanghai domain; signed-transaction admission,
fees and full-block composition remain separate obligations.

The saved raw execution recipe was replayed through the guarded compiler.
All original 897 component IDs/names, visit counts, ordered resource/call
tuples and the independent typed public claim match the accepted original
message. Physical frames were regenerated; no old physical layout was padded
or reinterpreted. All 4,821 opcode steps and 12 child calls/returns remain
covered. Complete local/public/permutation closure passes; changing the gas
or log-hash claim is rejected by the witness validator.

The fixed native-aware boundary bridge has 912 definitions. The actual
message has 21,062 visits across 194 active source definitions, 800,560 source
words and 326,021 retained Boolean row-packs. There are no native visits,
receipts or pending cryptographic checks. The two actual block ECRECOVER calls
still require complete message integration.

The accepted proof is 243,385 bytes. A changed public statement fails proof
verification. Four workers and a 24 GiB address-space cap were used; both
attached gates exited 0 and were reaped. Single observed times were 835.99 ms
for complete proving, 193.77 ms for verification and a separate 19,384.56 ms
for key construction. These are correctness-gate observations, not warmed
performance comparisons or an IOP-only breakdown. Proof-gate peak RSS was
2,781,944 KiB.

[Replay report](replay-report.json), [proof report](proof-report.json),
[retained geometry](geometry-totals.json), [active CSV](active-components.csv),
[replay manifest](replay-manifest.json) and [proof manifest](proof-manifest.json)
record exact provenance and limits. The large regenerated witness/proof remain
in the external HDD artifact directories recorded there.

Reproduce with [tx0_guarded_replay_run.py](../tx0_guarded_replay_run.py), then
[message_proof_run.py](../message_proof_run.py) using the guarded source,
appended worker, selected index 0, initial allocator 1 and exact replay output.
Both compile only their driver against the hash-pinned frozen runtime.
