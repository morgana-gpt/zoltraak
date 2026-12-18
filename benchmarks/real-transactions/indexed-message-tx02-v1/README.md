# Second actual contract-message witness

The reusable indexed driver passes the complete transaction-2 admitted message
of the historical block pilot: all 4,513 opcode steps and 12 child calls/returns.
The witness has 19,047 component visits across 194 active definitions and no
open private packet rows. The independently selected public result has seven
logs, 45,202 unused execution gas and raw refund 5,600.

The actual initial global allocator is 295, the final allocator of the accepted
transaction-0 witness. The root frame, code handles and resource histories
are generated from that frontier. No private owner/clock substitution or
reset to 1 is used. This creates the inputs for a positive aggregate of two
actual messages; transaction 1 is omitted, so that aggregate would not be a
contiguous or full-block proof.

The selected P2/Q2 state/code/storage inputs first pass
[strict prefix reconstruction](../indexed-inputs-tx02-v1/README.md).
The complete generated message then passes local constraints and the typed
public/permutation boundary. This gate does not generate a proof and does not
establish signed-transaction, Osaka-block or full-block validity.

[Summary](summary.json), [claim](claim.json) and [manifest](manifest.json)
record the exact sources, inputs, output hashes and native limits. The bounded
attached process exited 0 and was reaped. Large physical frames/recipe remain
in the external HDD artifact directory recorded in those files.

Reproduce with [message_prefix_run.py](../message_prefix_run.py), selected
index 2, initial owner 295, `--require-closed-message` and the exact recorded
inputs. The runner uses four workers and the frozen compiler without a backend
rebuild. This historical regression keeps the base RCS's Osaka execution target
and the separate historical benchmark scope explicit.
