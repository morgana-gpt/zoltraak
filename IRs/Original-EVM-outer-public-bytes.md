# Public bytes, native obligations and withdrawal completion

Source-only followup to the
[forward accounting stage](https://github.com/morgana-gpt/zoltraak/blob/88a9d27d62cc9957674a16061f6065610f46b97a/IRs/Original-EVM-forward-accounting-consumer.md#L1-L36).
The new `outer_public_bytes.py` is a bounded pure helper. The existing new outer
consumer calls it after its actual proof/signature checks and forward MPT fees.
No helper, checker, extraction, build or proof was executed for this leaf.
No circuit, runtime, opcode driver or claim format changes.

The historical Shanghai fixture is retained. Source targets and acceptance
policies are unchanged: the current verifier pin remains the original 897→910
key; `SIGNATURE_EXECUTABLE_SHA=None` keeps the whole CLI unaccepting; the new
`NATIVE_EXECUTABLE_SHA=None` rejects nonempty native obligations until a trusted
checker is pinned. The guarded 898→912 verifier policy is not silently enabled.
All outputs retain `full_block_accepted=false` and outstanding semantic/header
and consensus obligations, even if every implemented data check succeeds.

## Exact byte-preimage input

The consumer now requires `--byte-preimages FILE`, at most 32 MiB. Schema 1 is:

```text
{
  schema_version: 1,
  transactions: [
    {index, transaction_hash, output: "0x...", logs: [
      {index, address: "0x20bytes", topics: ["0x32bytes", ...], data: "0x..."}
    ]}, ...
  ]
}
```

Each transaction index is local block index 0 through N−1. Each log index is
local to its transaction, matching PublicEvent, not a global receipt log index.
There must be exactly one record per verified claim, with no extra record or
field. Host log/return bytes may supply candidates for this file; no host status,
gas, receipt, state delta or authority field is accepted. The input is snapshotted
and hashed before use.

For every event, the helper checks the exact ordered index, 20-byte address,
active topic count, all 32-byte topics and zero unused public topic limbs. It
checks supplied log bytes against both public length and Keccak hash. It also
checks every supplied root output byte string against the public output size
and hash. Limb decoding is little-endian u64 limbs of the corresponding
big-endian integer, with explicit high-padding bounds for 160-bit addresses.
The public shape/hashes originate in the actual typed proof statement, whose
[event fields](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/src/programs/evm/root_public.rs#L113-L185)
remain unchanged.

Bounds are 4,096 logs, 1 MiB per data/output preimage, and 16 MiB combined raw
log/output bytes. Out-of-domain data fails closed. Root return bytes are checked
but are not added to Ethereum receipt fields.

## Canonical receipt, bloom and gas construction

Types come from the signature-recovered envelopes, never from supplied receipt
bytes. Cumulative charged gas is recomputed from the forward accounting rows
and checked against their exact running total. The helper encodes status,
cumulative gas, fixed 256-byte bloom and ordered address/topics/data logs using
the existing canonical RLP function. Legacy receipts are bare RLP; types 1/2
are their type byte followed by RLP, with no additional envelope wrapping.
[Pinned geth consensus encoding](https://github.com/ethereum/go-ethereum/blob/abeb78c647e354ed922726a1d719ac7bc64a07e2/core/types/receipt.go#L111-L139).

Bloom construction hashes each address and active topic, sets the three
specified 11-bit positions, and serializes exactly 256 bytes. Receipt blooms
are ORed for the block. Data bytes are bound by the event hash but are not bloom
elements. [Pinned geth bloom semantics](https://github.com/ethereum/go-ethereum/blob/abeb78c647e354ed922726a1d719ac7bc64a07e2/core/types/bloom9.go#L99-L147).
The implementation expresses this bit-set formula directly; it does not add a
dependency or copy a client interpreter.

The existing `indexed_root` computes the receipt MPT over raw consensus receipt
bytes indexed by RLP transaction index. For a prefix N<30, root/bloom/gas are
explicitly prefix values and no comparison to the full header is asserted.
For N=30, all three must equal the exact target header's receiptsRoot, logsBloom
and gasUsed. No independently supplied receipt/status/gas file is accepted.

## Exact native rows, never host-native inputs

After actual proof verification the controller takes `native_receipts` from
those exact canonical verified MessageClaims. `native_obligations` preserves
their typed fields unchanged, checks dimensions/run/owner/clock/uniqueness, and
writes that array to `public-native-receipts.json`. Runs and expected count are
derived from this same bound array. There is no independently provided native
receipt file or host-frame-to-owner conversion.

For a nonempty array the controller requires a reviewed fixed binary hash and
calls the existing checker with `--input`, `--expected-count`, exact `--run`
values and a fresh output. `--host-input` is never used. Actual process success
is required; its input SHA/count must match the exact public array. The existing
checker performs address-1 recovery, successful 128→32-byte shape and 3,000-gas
checks. [Actual public-row crypto path](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/tools/rsp-offline-replay/src/bin/check_native_receipts.rs#L148-L194).
It retains high-s ECRECOVER semantics, distinct from low-s transaction admission.

There are at most 1,024 native receipts. Zero bound obligations cause no crypto
call and are reported as zero, not as performed cryptography. Invocation
completeness still requires the fixed source/bridge emitter/no-private-consumer
audit; no host inventory substitutes for that property.
[Fixed-source audit](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/src/programs/evm/message_proof.rs#L128-L168).
The pure fee function no longer rejects receipts itself: the actual fixed
verifier policy plus this mandatory crypto path own that decision. The active
original-only verifier still rejects every nonempty receipt claim.

## Withdrawals only at the complete settled root

The helper always checks the exact 16-entry withdrawal body's canonical indexed
MPT commitment against withdrawalsRoot, including u64 index/validator/amount and
20-byte address widths. For N<30 it explicitly refuses to apply withdrawals or
claim a final state root.

Only after the proof-bound ordered 30-message chain and forward fees establish
S30 does it call the existing strict withdrawal updater. That code credits
amount·10^9 wei, coalesces recipient aliases and authenticates each account at
S30 before writing; absent accounts require actual MPT nonmembership.
[Reused updater](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/reconstruct_prefix_roots.py#L14-L33).
It checks the complete resulting state root against the target header, retaining
unopened trie branches by hash. Sampled post-account fields are never used as
the result. Existing positive-withdrawal-amount and integer-overflow restrictions
remain; unsupported zero-amount general cases are not silently invented.

The new output `public-byte-completion.json` binds its receipt/native/withdrawal
results to the canonical verified-claims digest. The accounting report and
manifest include the source/input/output hashes. They are implementation
results, not input authority flags. No overall block acceptance is added.
Still pending are actual source gates/execution, trusted signature/native and
guarded-verifier pins, complete genuine 30-message proof coverage, and all
remaining fork/header/refinement/consensus checks. No Osaka fixture migration,
new cryptographic protocol or load-balance measurement is made here.

## Fixed-policy integration followup

The earlier source-only status above is historical. The
[policy integration](https://github.com/morgana-gpt/zoltraak/blob/e375753f40e7cb894bfb1bd85ea24c7f81e3d6f6/benchmarks/real-transactions/outer_forward_accounting.py#L20-L64)
now installs the trusted executable hashes supplied after their separate build
gates. `--verifier-policy original897` remains the default with the same original
source/key and verifier. `--verifier-policy guarded898` selects only the fixed
guarded source b97ccaaf…, appended worker c56dc2f6…, and program ID beginning
`[177,114,169,47]`. Paths may locate those exact bytes; there is no producer hash,
key, executable-policy override, or automatic policy selection from a proof.

The literal executable pins are:

| Purpose | SHA256 |
| --- | --- |
| Guarded final verifier | `b540a0f0d6fed0c1466d3af6d19d2a3f17c151b2d142ffa2c477a50ca0daf93a` |
| Signed-envelope decoder/recovery | `d6e3f31157e6e61ffee71bfb7d9c8aefec2c5894a93837def915fef04807e93f` |
| Public native-receipt checker | `dfa8006a3f9c49321039bd47b10b44f1deaf954a1170d449bdeaa3cf7a3a6f93` |

After successful execution of the selected verifier, the controller checks its
fixed source/worker/key identity, all four actual input digests, and the hashes
of canonical claims/statement/count outputs. It checks the contiguous run order
again on canonical claims. For the guarded policy, the native array must equal
the canonical claims' obligations and the trusted verifier's pending count;
the exact exported native bytes are copied unchanged to the checker's input.
[Output and native binding](https://github.com/morgana-gpt/zoltraak/blob/e375753f40e7cb894bfb1bd85ea24c7f81e3d6f6/benchmarks/real-transactions/outer_forward_accounting.py#L289-L338).
The underlying guarded consumer still requires actual final proof verification
before exporting those files and explicitly leaves recovery pending.
[Verifier export boundary](https://github.com/morgana-gpt/zoltraak/blob/d7dfbefd61f7813a080c16976737c82922bdb498/benchmarks/real-transactions/verify_guarded_message_batch.rs#L145-L198).

This integration leaf was checked by Python AST parsing, exact helper-source
hashes, both policies' actual source/worker/binary hashes, both crypto-binary
hashes, and a clean diff check. No executable, accounting calculation, replay,
build, or proof was run for it. Root owns the separate actual outer gate. There
is no actual native-bearing MessageClaim gate yet; zero receipts do not exercise
recovery. Nonempty verified obligations require the pinned native checker to
succeed, with its output bound to the exact input digest and count.

The independent source review found no concrete prepayment/refund/beneficiary
aliasing, receipt-encoding/bloom, or withdrawal/root-update blocker in the
supported historical types 0/1/2, successful-message domain. Those mathematical
routines and all twelve helper pins remain unchanged. This source review is
not an execution result or a complete refinement audit. Even after every
implemented check passes, the
[result](https://github.com/morgana-gpt/zoltraak/blob/e375753f40e7cb894bfb1bd85ea24c7f81e3d6f6/benchmarks/real-transactions/outer_forward_accounting.py#L339-L358)
retains `full_block_accepted=false`, the unproved fork-semantic flag, and the
remaining header/consensus and coverage obligations. The 0+1 gate is a prefix;
it does not establish the final receipt root, withdrawals, or complete block.
