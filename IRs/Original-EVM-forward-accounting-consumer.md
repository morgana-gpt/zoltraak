# First forward outer-accounting consumer

Source only; no build, signature check, proof verification or extraction was
executed for this leaf. It adds two files and changes no existing helper,
phase/fixture, circuit, runtime, driver or claim format:

- `tools/rsp-offline-replay/src/bin/check_block_transaction_signatures.rs`:
  canonical signature-only Alloy decoder/recovery; no Revm execution.
- `benchmarks/real-transactions/outer_forward_accounting.py`: strict forward
  prefix accounting, actual proof-verifier invocation and a deliberately
  unaccepting signature-binary integration gate.

The implementation covers the first accounting stage of the
[outer-verifier contract](https://github.com/morgana-gpt/zoltraak/blob/4c77e433bc456d7bd0945ae657eec6b005baf6db/IRs/Original-EVM-outer-verifier-implementation.md#L85-L151).
It does not report block acceptance, even after all its calculations finish.

## Current executable policy is deliberately unaccepting

`SIGNATURE_EXECUTABLE_SHA` is `None`. The CLI rejects before launching anything
until a trusted build of the new signature-only helper is reviewed and its
exact binary hash installed as a source constant. There is no CLI hash override,
signed-fields file, verification-result file, sender flag or accepted flag.
This is a concrete unfinished integration boundary, not an inferred proof.

The proof side is wired to the already accepted verifier-only executable SHA256
`6697d6bbdc0f641728545d2c8c629bfc36e8de75b2ddcd2f67260b3bf1c6476d`.
It invokes that binary on the exact claims, counts, header and proof snapshots
on every successful path. It then reads canonical claims from that fresh child
output, never a prior verification report. The binary performs the actual
final `Verifier::verify` and altered-claim rejection.
[Reviewed verifier implementation](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/verify_message_batch.rs#L68-L100).

That executable accepts only original source SHA256 `7dd868...a19bd`, core40975,
Rs64 and the original 897→910 key. Native receipts are forbidden by that fixed
policy. The new guarded 898→912 consecutive 0+1 proof needs a separately
reviewed verifier policy and binary/source pins; this consumer does not silently
admit it. The old 0+2 pair is not a contiguous prefix and is explicitly rejected.
The accounting path requires claims for exactly 0 through N−1, N ≤ 30, with the
independently derived admissions including fresh run/generation/input labels.

## Independent signature data

The Rust helper takes only an array of exact raw signed envelope hex strings
and a fresh output path. For each envelope it uses the existing locked Alloy
types to decode EIP-2718, requires exact re-encoding with no trailing bytes,
accepts only protected mainnet types 0/1/2 and a CALL target, explicitly rejects
high-s before recovery, then derives the sender and all consumed fields from
the signed bytes. Its output binds the raw-input SHA256 and transaction hashes.
No supplied sender or decoded transaction is an argument.

This is the same signature API already used in
[the existing host decoder](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/tools/rsp-offline-replay/src/main.rs#L342-L368),
with the execution loop omitted. It uses the existing Cargo.toml/Cargo.lock,
adds no dependency, and supports only this bounded historical profile. Alloy's
decoded fee-cap width here is u128; this is not a new general uint256 envelope
implementation. Native ECRECOVER and transaction low-s rules remain separate.

After source review, root may build only this binary using the existing host
cache; this leaf does not launch that command:

```sh
cargo build --locked --offline --release -j 4 \
  --manifest-path tools/rsp-offline-replay/Cargo.toml \
  --bin check_block_transaction_signatures \
  --target-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-build-v1
```

No RCS backend or Lean rebuild is needed. The trusted binary pin and any guarded
proof policy must be reviewed before the outer CLI is runnable.

## Forward calculation actually implemented

The consumer hashes the exact pinned block bundle, independently reconstructs
parent/target header hashes, parent relation/base fee and canonical signed
transaction trie. It uses the signature helper's recovered fields, not JSON
`from`, `gasPrice` or host status. Header/body utilities are reused as functions;
their prior audit flags are never accepted as input.

The node database starts from raw bundle MPT nodes and imports only raw,
digest-checked provider node preimages. It ignores provider `candidate_message`,
root labels, cached account fields, storage observations and all resource
handles/clocks. No fact file, host trace, state delta or phase file is a CLI
argument. Missing required MPT nodes fail. A node whose hash is present in a
different historical tree has no authority unless lookup at the actual current
root reaches that hash. The unchanged strict MPT lookup/update primitives are
[here](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/audit_block_input.py#L83-L127)
and [here](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/reconstruct_state_root.py#L108-L146).

For each verified claim i in order:

1. Start S_i at the parent root for i=0, otherwise at the previous computed
   fee-settlement root. Check actual sender nonce/empty code/balance by MPT.
   Check intrinsic gas including duplicate access-list charges, nonce/gas
   widths and gas-pool admission against prior cumulative charged gas.
2. Derive effective price from signed caps and header base fee. Check full
   integer G·feeCap + value affordability. Increment nonce and debit G·price
   by actual MPT updates to obtain P_i. Require equality with claim.old_root.
3. Derive the complete admission using recovered sender, exact signed target,
   value/input, gas budget and block environment/warm sets. Compare it to the
   actual proof-bound typed admission. The bounded historical environment is
   the existing admission factory, not a new Osaka admission implementation.
4. Read Q_i, unused gas L and signed raw-refund bits from that proof-bound
   claim. Require proof-bound success, 0 ≤ L ≤ G−intrinsic, and nonnegative
   raw refund in this initial profile. Put u=G−L, rho=min(rawRefund, floor(u/5)),
   charged=u−rho. These are ordinary Python integers, not field arithmetic.
5. Authenticate accounting actors at Q_i. Credit sender (L+rho)·price and
   beneficiary charged·(price−baseFee), coalescing aliases before updating the
   trie. The resulting root is S_(i+1). No message-value debit is repeated in
   the outer layer. No reverse-fee or full-state-delta transition occurs.

If N=30, cumulative charged gas must also equal header gasUsed. The consumer
exports exact S/P/Q/settled roots, computed preparation/fee changes, gas values
and the actual verified-claims digest. These are conditional accounting
results; no target state root is asserted before withdrawals.

The implementation uses the existing
[account arithmetic and admission functions](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/derive_message_boundaries.py#L30-L112),
but never calls that script's host-delta/reverse-fee main.

## Bounds and remaining gates

Imports/helper hashes and the exact frozen proof binary are checked. The
eventual runnable path uses the existing attached-process helper with 180-second
per-child deadlines, four workers and combined 24 GiB address space. It snapshots
the public proof inputs, requires a fresh external HDD output, and reaps children
on cancellation/error. Each provider file is at most 16 MiB, the selected union
at most 64 MiB and 100,000 unique nodes. None of these bounds admits a missing
lookup or changes a trie value to zero.

Still pending: trusted signature-helper build/pin; reviewed guarded verifier
policy; actual execution of this source; enough raw S_i/Q_i accounting paths
(P/Q labels alone do not supply them); failed root messages/negative refunds;
native receipt verification under a matching fixed key; receipt/log-data
preimages, bloom and receipt trie; withdrawals/final state root; complete block
coverage; and semantic historical-fork compatibility plus parent consensus
authentication. Historical Shanghai remains the data set; Osaka remains the
base RCS target. `full_block_accepted` is always false in this stage.
