# Indexed inputs for the remaining pinned block messages

This is a source-only interface checkpoint, based on the complete tx0 gate at
`f17dff2b12d6687c3325ee91679a751d9001e90d`. No indexed extraction, Rust
compilation, witness generation or proof ran. The old `tx0_trie_inputs.py` and
`tx0_message_claim.rs` files remain byte-for-byte unchanged, including their
existing CLI/API and tx0 output semantics.

## Extraction contract

The new `benchmarks/real-transactions/message_trie_inputs.py` requires explicit
`--transaction-index i`, with 0 ≤ i < 30, plus `--bundle`, `--facts`, `--phases`,
selected `--delta`, `--resources`, `--trace`, and a fresh external `--output`.
For i > 0 it also requires `--prefix-deltas-dir`, containing exactly named
`state-delta-00.json` through `state-delta-(i−1).json` for the needed prefix.
Extra later files are not consumed or assigned authority.

The block bundle, authenticated parent facts and phase directory keep the exact
checked tx0 hashes. New `message-input-pins.json` hash
`295d4fd0caf67ac0645daae27304a51330edc9b69ebf415a4b7e7f843ab6b3bc`
records all 30 selected transaction hashes, delta hashes, existing full-trace
hashes and resource-advice hashes. The extractor checks that manifest hash,
the exact selected files, and every consumed prior delta against the separately
pinned phase file. These are pins for reference data, not execution proofs.

Starting from the authenticated block-parent root S₀, the extractor applies
each preceding committed transaction delta in order. Every before/after root
must equal that prior phase's Sⱼ/Sⱼ₊₁, and the result must equal the selected
phase's Sᵢ. It then checks:

- Sᵢ → Pᵢ: exact sender nonce increment and effective-price prepayment, with
  actual nonce/code/existence and maximum-fee-cap affordability checks.
- Sᵢ → Sᵢ₊₁: actual selected committed delta, including zero storage writes.
- Sᵢ₊₁ → Qᵢ → Sᵢ₊₁: reverse and reapply the exact sender gas-refund and
  beneficiary fee changes, with the same strict MPT updater.
- Every reconstructed root, accounting change and raw refund/gas value against
  the pinned phase, plus signed-envelope hash and exact independent admission
  and ordered public outcome against the selected raw body/reference trace.

No unknown account/slot/node becomes zero. The unchanged strict account/storage
lookups permit zero only after authenticated nonmembership/empty-trie lookup.
The generalization reuses the checked
[lookup/path primitives:134–190](https://github.com/morgana-gpt/zoltraak/blob/f17dff2b12d6687c3325ee91679a751d9001e90d/benchmarks/real-transactions/tx0_trie_inputs.py#L134-L190)
and existing
[account/fee root arithmetic:44–63](https://github.com/morgana-gpt/zoltraak/blob/f17dff2b12d6687c3325ee91679a751d9001e90d/benchmarks/real-transactions/derive_message_boundaries.py#L44-L63).

## Schema v2, no owners or clocks

Output is `message-trie-inputs-{i:02}.json` plus a compact manifest.
`transaction_index`, `transaction_hash`, `bundle_sha256` and `fork=Shanghai`
identify the selected message. `roots` has exactly these descriptive keys:

| Key | Meaning |
|---|---|
| `before_transaction` | Sᵢ, after all prior settled deltas |
| `prepared_message` | Pᵢ, after actual prepayment/nonce increment |
| `message_result` | Qᵢ, before irreversible fee settlement |
| `settled_transaction` | Sᵢ₊₁, before the next transaction / withdrawals |

`accounts[lowercase 0x20-byte address].before` is the account at **Pᵢ**;
`.after` is at Qᵢ. Both expose `exists`, `nonce`, `balance`, `storage_root`,
`code_hash`, `value_rlp`, `limb_views` and `proof_path`, in the checked tx0 shape.
Nonce/balance are hex quantities, roots/hashes are exact 32-byte hex strings.
Root sender and target are always selected. Their Pᵢ balances are not current
balances after subsequently generated message value transfers.

`codes[code_hash] = {bytes,length,addresses}` contains actual nonempty byte
images verified against their digest. It supplies no code handle.
`storage[address][slot].original_value` comes from **Sᵢ**, `initial_current`
from Pᵢ and `final_current` from Qᵢ; the strict prepayment storage-identity check
remains. Parent-fact crosschecks still use the block parent S₀, not Sᵢ.
Proof preimages stay deduplicated in `nodes`; no raw trie/code blobs enter Git.

Provenance retains `bundle`, `facts`, `phases`, `trace`, `resources`, `delta`,
the pin manifest and each consumed `prefix_delta_{j:02}`, including exact path,
SHA256 and byte size. `root_derivation.checked_prior_deltas` records every
checked prefix transition. No host frame ID becomes a circuit frame, clock,
generation, epoch, code handle or accepted private endpoint.

## Typed indexed public claim

New `message_claim.rs` exports:

- `public_claims(boundaries, index) -> Result<PublicClaims>`.
- `assemble(boundaries, index, actual_admission, actual_initial_allocator,
  actual_final_allocator, actual_native_receipts) -> Result<MessageClaim>`.

Both admissions are compared after parsing/serializing the same typed schema.
The selected run/generation remain `18_884_864 * 64 + index`, initial clock 10,
with the exact per-index input owner/bytes/environment/warm sets from the
independent phase. Expected ordered events, output hashes, raw refund and
unused execution gas are selected from that phase, never a witness report.
Initial and final allocator arguments are actual `[27,next]` rows; no reset to
1 occurs inside the generic helper. The driver must join consecutive actual
allocator endpoints when building one aggregate witness. Native receipts are
actual emitted public rows and still need the independent cryptographic checker.
They do not add a private-boundary escape.

Complete
[typed message validation:128–170](https://github.com/morgana-gpt/zoltraak/blob/f17dff2b12d6687c3325ee91679a751d9001e90d/src/programs/evm/message_witness.rs#L128-L170)
and the actual proof bridge remain mandatory. The constructor's boundary calls
only check public schema. It does not authenticate a supplied allocator row or
derive it from a guessed owner count.

## Next message and explicit limits

Tx2 is the lowest-novelty nonempty continuation: same router address/code hash,
same sender and opcode-byte set as tx0, with 4,513 steps, 13 host frames and 7
logs. Tx18 is shorter (3,426 steps) but introduces additional opcode bytes.
The reference tx2 phase has run 1,208,631,298, execution budget 105,022, unused
execution gas 45,202 and raw refund 5,600. Its hash is
`0x96c238d395459dc797208f25d20f87b3f9da2755f45c4244b8ab6050a431f997`;
P₂ is `0xce89d90f1f111713cd5bb9a84fce6564c6be7349687d671fb440a1c15610a0d6`,
Q₂ is `0xe111a623d61251d8757aa5df0e09b7a8334e6a2dc0700c76a4b9166680fe5446`.
These are reference expectations pending the indexed extraction/generation gate,
not relabeled tx0 data or an accepted tx2 execution proof.

Matching opcode bytes does not establish every numeric/conformation domain.
The Python path remains limited to this pinned block's CALL transactions and
existing unambiguous fee actors; missing proof/code, creation/deletion ambiguity
or unavailable observations fail closed. The Rust expected-output profile is
successful messages with nonnegative raw refunds and current memory bounds.
Tx16/22 native calls need actual public receipt linkage and outer recovery
checks; neither helper manufactures those receipts. Final histories, trie
preimages, all frames, resource closure, fixed fork restrictions, batch ownership
and enclosing transaction/block authentication remain separate coordinator/proof
obligations. No newly indexed message is claimed checked at this checkpoint.
