# Strict provider inputs for all 30 historical messages

All 30 indexed provider-input extractions pass for the pinned historical
Shanghai block. Each starts from its exact preceding settled state, applies
the checked nonce/prepayment changes, reconstructs P_i/Q_i and roundtrips the
forward fee settlement. Accounts, storage and code use strict authenticated
MPT lookups; missing data is an error. The serial controller checks every
input/output identity, root and producer hash and reaps each child.

The outputs contain 214 selected account occurrences and 486 storage-slot
occurrences across messages. These totals include repetition across messages.
The outputs supply state/code/storage candidates without assigning circuit
owners, history clocks or private endpoints. This is not EVM re-execution,
component witness generation, a proof, Osaka block validation or an occupancy
measurement.

[Batch report](batch-report.json), [input manifest](input-manifest.json) and
[summary](summary.json) pin the controller, all inputs, all 30 output hashes
and external HDD locations. The bounded attached controller exited 0 and was
reaped; all extraction children were reaped. One child runs at a time within
the combined 24 GiB address-space budget.

Reproduce with [run_message_trie_inputs.py](../run_message_trie_inputs.py)
and the exact bundle/facts/phases/delta/resource/trace directories recorded in
the manifest. Runtime/public-circuit files are streamed only as provenance
metadata; no native RCS library is loaded by this extraction controller.
