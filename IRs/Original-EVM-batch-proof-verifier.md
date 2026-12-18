# Verifier-only actual message-batch gate

This leaf adds `benchmarks/real-transactions/verify_message_batch.rs` and
`verify_message_batch_run.py`. The initial source leaf was uncompiled and unrun. The root-owned gate now
passes actual final verification and altered-claim rejection; see the
[execution evidence](../benchmarks/real-transactions/message-pair-verifier-only-v1/README.md).
They implement the proof-binding step of the
[outer-verifier contract](https://github.com/morgana-gpt/zoltraak/blob/4c77e433bc456d7bd0945ae657eec6b005baf6db/IRs/Original-EVM-outer-verifier-implementation.md#L153-L189),
not the complete outer block verifier.

The single policy is the original 897-source journal-frontier JSON SHA256
`7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`, frozen
core `40975fb1eab0be883f924073c25b926482462bd1`, Rs64/default profile and the
exact program ID recorded by the accepted 0+2 pair. It requires the same
910-component typed bridge and one entry. There is no unknown-source allowlist,
source override or guarded/native-worker policy. Adding a new fixed source/key
requires explicit review and pins.

The driver takes only:

```text
FIXED_SOURCE CLAIMS_JSON COUNTS_JSON HEADER_JSON PROOF_BIN FRESH_OUTPUT
```

It compiles the pinned public source, constructs `MessageProofBridge::new`,
rebuilds `statement_many` from typed claims/public counts and calls the final
`Verifier::verify`. It never calls `prepare_many`, reads witness frames, invokes
a prover or accepts a serialized statement/producer acceptance flag. There are
1 through 30 claims, 897 u32 counts per claim, at most 10 million original
visits; inputs have explicit byte bounds. The fixed source has no public native
receipt emitter, so every claim must have zero native receipts. No native
cryptography is performed or implicitly certified.

After actual verification, the driver changes only the last public claim's
unused gas by XOR 1, reconstructs its typed statement and requires rejection
against the same key/header/proof. The change stays within the u32 structural
gas domain. Verified canonical claims, canonical counts, reconstructed statement
and their SHA256 digests are written only after both gates succeed. Input-byte
digests, proof hash and fixed key ID are retained. Typed claims may normalize
omitted default fields; raw-input and canonical-output hashes are distinct.

The runner either receives all four explicit public inputs or extracts the
known pair's claim array and per-component `visits` from its report/geometry.
These extracted values remain untrusted and go through the actual verifier.
It does not consult `report.accepted`. Pair mode pins all five artifact hashes,
including the actual proof and header, and compares the newly reconstructed
statement to the old statement only as an additional diagnostic after actual
proof verification. The old statement never enters the verifier.

The accepted pair itself omits transaction 1 and verifies no transition between
the two cuts. [Exact prior producer/verification boundary](https://github.com/morgana-gpt/zoltraak/blob/e2ce09ec6a26f5b85aef2115ece31e4301e2b82a/benchmarks/real-transactions/message_pair_proof.rs#L227-L272).
No signed admission, P/Q fee chain, block transaction coverage, receipt/bloom,
withdrawal or Osaka validity follows from this gate.

## Root-owned first run after source review

Run from the isolated checkout; no invocation was made in this source leaf:

```sh
python3 benchmarks/real-transactions/verify_message_batch_run.py \
  --pair-artifacts /home/codex/work/evm-message-proof-artifacts/block-path/message-pair-0-2-proof-v1/proof \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-pair-verifier-only-v1
```

The defaults name the exact pinned original JSON and runtime manifest. For an
explicit public batch, replace `--pair-artifacts` with `--claims`, `--counts`,
`--header`, `--proof`; the source/runtime/key policy stays unchanged. The outer
consumer must compare typed verified claims to its independently derived
admissions and roots and must supply transaction-index coverage itself.

The runner checks the pinned runtime manifest SHA256
`91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48`, core,
native flags and all 92 frozen library hashes. It compiles only the driver,
using four selected frozen direct aliases and `target-cpu=native`; no backend,
dependency or Cargo build is launched. Driver and runner hashes, full compile
command, exact public input snapshots, executable hash, runtime/library
identities and output hashes are recorded.

There is one attached child at a time, four native/Rayon workers, a combined
24 GiB address-space cap (512 MiB controller reserve), and a per-phase deadline
of 180 seconds by default, never more than 600. Cancellation, timeout and error
terminate/wait the process group, escalating to kill; Linux parent-death signal
protection covers an abruptly killed controller. All artifacts require a fresh
directory under the external HDD artifact root. There is no timing benchmark,
new proof, general receipt framework or complete block acceptance claim.
