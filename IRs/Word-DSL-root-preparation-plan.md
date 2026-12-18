# Root preparation, prepayment and accounting ledger

## Status and existing boundary

This is a producer/ledger proposal, not a runtime implementation. It adds
no primitive, channel number, caller-supplied paid/fees-done bit or lifecycle
job. The implemented [root-message completion](Word-DSL-root-message.md)
still requires an owned terminal-root lease from a missing actual issuer.

The existing
[`AdmittedMessage`](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/src/programs/evm/admitted_message.rs#L62-L75)
contains a message value, post-intrinsic gas, input/environment and prepared
warm sets. It contains no transaction nonce, original gas limit, fee caps,
signature or prepayment ledger. Its
[normalizer](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/src/programs/evm/admitted_message.rs#L133-L169)
checks representations and produces literal message authorization.
It does not execute nonce or gas-payment updates.

Legacy [RootAdmission](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L3-L6)
explicitly starts after transaction preparation. Its
[setup](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L46-L98)
allocates a frame and starts a separate empty journal. A word implementation
must instead retain the one combined-block journal and separate transaction
scope from persistent epoch. It must not turn that legacy input into a new
claim that fees were paid.

## Definition 1. Transaction identity and preparation gate

A **transaction identity** is
`[run, transaction_scope, T, F_tx, F_block]`.
Run owns the combined block journal; the fresh transaction scope is below
2^31. T is the first stateful preparation/snapshot clock. F_tx bounds the
transaction's eventual accounting and cleanup; F_block bounds the block.

The **preparation gate** consumes the previous actual settlement completion
and matching retained head before any sender nonce/balance read or original
snapshot. T is strictly after the previous cleanup end. The first transaction
uses the admitted block-start gate and initial head. Pure parsing/signature
computation may run earlier, but cannot authorize stale state reads.

The gate transfers one head through preparation; it never creates an
independent head. Irreversible preparation does not append reversible undo
records. A preparation cursor may carry the actual top/frontier while the
live head is suspended, then return that exact top at a later actual clock.

## Definition 2. Admitted transaction input

An **admitted transaction input** binds this transaction identity to:

- Actual recovered sender and the exact signed envelope fields: transaction
  type, chain/nonce, original gas limit G, target/creation, value and data.
- Fee fields and the block's actual beneficiary, base fee and blob policy.
- Exact ordered access/authorization/blob lists and their counts, not merely
  a prover-selected subset or a hash/owner promise.
- An immutable input view whose descriptor length and padded words are tied
  to those actual transaction bytes. Owner/base are VM embedding labels,
  not additional signed Ethereum fields.

The [type-2 header closure](Word-DSL-header-catalogue.md) now binds actual
RLP fields, complete data/access-list counts and fee arithmetic to immutable
signed bytes. It does not authenticate the signing hash, signature, block
context or account state. Other envelope types and transaction commitment
binding remain missing producers. Until supplied, an experiment must state
its exact owned literal admission assumptions. There is no private Boolean
that substitutes for actual admission.

The fixed fork profile must select intrinsic/floor and authorization rules.
Existing message execution does not implement that full transaction profile.
In particular, a post-intrinsic budget alone does not encode a transaction's
calldata gas floor; [EIP-7623](https://eips.ethereum.org/EIPS/eip-7623#specification)
requires the original limit to cover both intrinsic cost and the floor.

## Definition 3. Actual prepayment

The **prepayment producer** consumes the admitted transaction input, the
preparation gate and actual sender kind-16/scope-zero account histories.
It performs the following state transitions before the root rollback mark:

| Item | Actual operation | Rollback treatment |
| --- | --- | --- |
| Sender nonce | Compare to the envelope nonce; increment once without 64-bit wrap | Irreversible transaction preparation |
| Sender balance | Validate affordability including message value; debit actual upfront gas and any nonrefundable blob charge | Irreversible; do not transfer message value here |
| Sender metadata/hash | Preserve code/epoch bindings; materialize a previously absent sender consistently if required | Irreversible |
| Authorization list | Execute actual ordered signature/account/nonce/code updates and accumulate its refund baseline | Irreversible, before message execution |
| Initial warmth | Derive the complete prepared sets from the actual transaction/prelude | Prepared transaction scope |
| Execution gas | Derive E = G − I from the actual intrinsic cost I | Root receives E, with no CALL fee, 63/64 cap or stipend |

All values retain their semantic widths: sender addresses 160 bits, nonce
64 bits, balances/prices/value 256 bits and G/E below 2^32. Intrinsic and floor
costs must be checked in their complete representation before narrowing.
Counts may first be bounded against G, then used in bounded integer gas
arithmetic; truncating a large byte/list count is not a validation.

For a nonblob normalized fee-cap profile, let F be the maximum fee, U the
priority cap and β the block base fee. Require F ≥ β and U ≤ F, derive
τ = min(U, F − β), p = β + τ, validate B ≥ G·F + value, and debit G·p.
Legacy fixed-price normalization sets F = U = gas price.
The products/sums are ordinary integers and may not wrap or be replaced by
F64 multiplication. These constraints follow the
[EIP-1559 fee specification](https://eips.ethereum.org/EIPS/eip-1559#specification);
they are proposed actual source work, not existing prepayment evidence.
Blob envelopes must additionally validate their own cap/affordability and
actual nonrefundable charge before claiming coverage of that profile.

The current chiplets do not make a 32-by-256-bit integer product into a
single field product. The [checked bounded integer helper](https://github.com/morgana-gpt/zoltraak/blob/078304a2b9f4a4001fd404716e5f98e2da81d33d/IRs/Word-DSL-gas-price-product.md#L5-L49)
now supplies that full five-limb product using existing Narrow21, addition
and slice operations. Its pure proof gate does not yet perform the funded
comparison, debit actual sender histories or issue preparation authority.
No opaque price predicate is used.
Sender code eligibility is also a real account/code check under the
selected fork; signature recovery alone establishes neither that condition
nor funding or the current nonce.

An absent sender that becomes present through its nonce update also needs
the present empty-code hash convention, not the internal absent hash zero.
Nonce/fee changes preserve its separately admitted empty-storage epoch;
they do not reset storage or mint a fresh epoch. The actual account/epoch
admission must establish that an absent account's epoch starts empty.

For authorization transactions, processing follows the outer sender nonce
increment and may increment the same sender again. Code changes preserve
storage epoch. Their refund baseline and surviving updates cannot be erased
by a later root failure. These are requirements of
[EIP-7702 authorization processing](https://eips.ethereum.org/EIPS/eip-7702#behavior),
not a claim that those producers have been implemented.
Failed entries must follow the actual skip rules; a private validity bit
cannot omit an otherwise valid authorization update.

## Definition 4. Prepared root-message authority

The **prepared root-message authority** is the proposed owned record

`PreparedRootMessage(identity, prepared_clock, kind, sender3, target3, value4, execution_gas, input_owner, input_base, input_length)`.

It is emitted only after actual prepayment, authorization/warmth processing
and the complete environment/blob replacement in Definition 7. It binds
E = G − I and the actual message inputs to the same transaction. It is
neither a free request nor a trusted prepaid bit.

The **root setup producer** consumes this authority, the actual retained head
and runless allocator `[27, next_owner]`. It allocates the fresh root frame,
advances the allocator without wrap, and issues the real resource demands:
RAM/stack scratch demand 5 and
[cold profile demand 113](https://github.com/morgana-gpt/zoltraak/blob/73b8c7af599abb678b7156d6d495c76815e0962a/ZoltraakEVM/ZkEvm/WordDsl/ColdFrameDeclarations.lean#L16-L43).
Their limits and final clocks are resource promises, not fee/admission facts.
Use F_block when later output/authentication readers can outlive the root.

Root setup binds the allocated frame to both this prepared authority and the
[accounting ledger](#definition-6-accounting-ledger). It starts ordinary root
resolution/frame initialization/launch through actual owned continuations.
It cannot use a child CALL entry with a fabricated parent or child token 25.

Cold initialization uses actual sender, target and value. The calldata
descriptor is `[input_owner, input_base, input_length, 2]`; returndata,
message-local refund and depth start at their genuine zero cells. The
existing thirteen-key profile's parent-continuation cells stay zero; root
setup emits no child/parent continuation. Storage context 0x102 uses
the actual original storage-owner epoch, static false and this transaction
scope. Delegated code selection must not substitute the delegate's epoch.
Legacy root frame
[conflates its old generation into context](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/Circuit/RootFrame.lean#L12-L33);
the word producer must use the corrected typed StorageContext instead.

## Definition 5. Mark placement and reversible effects

The **terminal-root lease issuer** captures the actual head top after all
irreversible preparation and before the first message value/touch effect.
Readonly resolution may occur between capture and those effects; no
reversible account effect may precede capture. For ordinary terminal CALL
it emits the existing RootLease 114 for the freshly allocated frame.

The head's old committed prefix remains intact. Message value debit/credit,
materialization, empty touch and permitted lifecycle changes append actual
old values starting at that captured mark. Sender funding is checked against
the balance after gas prepayment. Self transfers coalesce aliases; no second
nonce increment belongs here. Root failure reverses only this message suffix,
so nonce, gas payment and authorization effects survive.

CREATE must escrow the captured mark until actual deployment finalization.
It must not expose lease 114 beside an unvalidated constructor halt.
The current root-native namespace-2 zero-copy question remains a separate
terminal-view ABI decision.

The smallest first issuer can target ordinary nonnative CALL while the
full transaction/prepayment producer is still conditional. Such an issuer
would establish actual frame allocation, mark capture and launch; it would
not retroactively prove the assumed prelude.

## Definition 6. Accounting ledger

The **accounting ledger** is a separate owned record produced by actual
prepayment and bound to the allocated root by root setup. It contains:

| Field | Meaning |
| --- | --- |
| Transaction-root identity | Same run/scope/frame and T/F_tx/F_block as the lease/outcome |
| Sender and beneficiary, three limbs each | Actual debit/refund and proposer-credit owners |
| Original gas limit G | Before intrinsic gas and execution |
| Intrinsic gas I | Actual fork-selected intrinsic cost used for E = G − I |
| Floor gas H | Actual fork-selected transaction floor; a fixed profile chooses its rule |
| Effective price p, four limbs | Price charged to the sender and written to GASPRICE |
| Priority fee τ, four limbs | Proposer credit per charged gas unit |
| Irreversible refund baseline | Refund from actual prelude authorization processing |

These are derived producer outputs, not caller-chosen quotes. With the
current six-word root identity this is 24 payload words; a future tag would
make 25. The ledger is held once alongside execution, not copied through
each opcode, journal entry, blob row or hot context. Nonrefundable blob
charges are established upfront and are not refunded by message completion.
Any separate block/blob accounting receipt must bind the same transaction.

Later irreversible accounting consumes this ledger together with the actual
RootMessageOutcome. It uses unused message gas with G/I, checks the total
eligible refund from baseline plus signed message delta, applies the selected
cap/floor rules, and performs actual sender reimbursement/proposer credit
before cleanup. The refund cap is a transaction-end operation
([EIP-3529](https://eips.ethereum.org/EIPS/eip-3529#specification)).
On root failure the message delta is zero; the irreversible baseline remains.
No independently supplied AccountingDone or private callee can skip these
history writes and arithmetic.
Sender/beneficiary aliases must be coalesced or updated at distinct actual
timestamps; two parallel writes to the same balance cannot substitute.
These credits finish before empty-account cleanup evaluates balances.

The symbolic authorities/ledger need not become separate components.
Fixed prepayment and environment updates may be fused; the accounting
ledger remains a single owned object while variable list work is batched.

## Definition 7. Transaction-varying environment histories

With one block journal, run remains the same across transactions. The old
[batch normalizer rejects repeated runs](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/src/programs/evm/admitted_message.rs#L295-L307);
it cannot silently become a multi-transaction block admission interface.

Namespace 6 has memory tuple
`[1, 6, run, key, time, value4]`. Exactly these keys vary per transaction:

| Key | Replacement from the same admitted transaction |
| --- | --- |
| 0x32 ORIGIN | Canonical sender word `[low64, middle64, high32, 0]` |
| 0x3A GASPRICE | Actual derived effective price p, four limbs |
| 0x49 blob count | `[N, 0, 0, 0]`, with N the actual admitted blob-list length |

The block-constant keys 0x41 COINBASE, 0x42 TIMESTAMP, 0x43 NUMBER,
0x44 PREVRANDAO, 0x45 GASLIMIT, 0x46 CHAINID, 0x48 BASEFEE and
0x4A BLOBBASEFEE remain immutable across the whole block.
The [existing getter](https://github.com/morgana-gpt/zoltraak/blob/73b8c7af599abb678b7156d6d495c76815e0962a/ZoltraakEVM/ZkEvm/WordDsl/Environment.lean#L13-L43)
can keep its exact value-preserving history interface.

Blob words use a different KV tuple:
`[1, 19, 0, 0, 0, run, index4, time, hash4]`.
Here run is the resource scope and the 160-bit owner is zero. Preparation
replaces every index 0 through N−1 with the corresponding actual admitted
versioned hash. A checked index cursor and exact list facts, bound to
run/scope/preparation, must establish the complete prefix before execution
is released. A caller-chosen prefix or privately reported N cannot suffice.

Rows at indices ≥N may retain stale values. The current
[full-width bound and inactive history pair](https://github.com/morgana-gpt/zoltraak/blob/73b8c7af599abb678b7156d6d495c76815e0962a/ZoltraakEVM/ZkEvm/WordDsl/IndexedEnvironment.lean#L13-L67)
make them unreadable in that transaction. If the next N grows, every newly
active index is overwritten from the next admitted list before execution.
For N = 0 no blob row is required and every BLOBHASH result is zero.
Blockhash namespace 18 stays immutable for the block.

Only the owned preparation chain may perform these updates after the prior
settlement gate. Old values/timestamps come from actual histories; writes
advance their timestamps. All opcode clients remain readonly within one
transaction. PreparedRootMessage is released after the complete prefix and
the three replacements, at an actual prepared clock P. First execution is
strictly after these writes. Same run, transaction scope, T/F_tx/F_block,
sender, price and P are bound through admission, ledger, cold context,
root setup and lease; there is no hot-context addition.

## Required provider/admission changes

Legacy [environment declaration](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L100-L118)
opens eleven values and closes the same values as readonly. That contract
must split into eight block-constant fields and three transaction-varying
fields with owned preparation writers. One possible mutable provider starts
the three fields at zero and closes their actual private final histories;
it must not add a second initializer per transaction.

Likewise a literal readonly namespace-19 provider per distinct run cannot
serve this combined block. A typed block-lifetime mutable provider initializes
each needed index once and closes its actual final history. Only verified
preparation-prefix writers and readonly BLOBHASH clients are admitted.
No broad generic namespace provider or independent read/write service follows.

Original snapshots keep the actual transaction-start T and start epoch.
Prepared warm-set initialization may need its separately named completion
clock after authorization processing; that clock must not replace T.
Current post-prelude host helpers must not be silently reused as proofs of
this new stateful preparation. Original access-list multiplicities determine
gas, while deduplicated sets determine warmth; these are different outputs.

## Missing producers and next implementation boundary

Still missing are transaction/signature/RLP admission, real prepayment and
its bounded integer products, authorization/prepared-warm-set processing,
mutable environment/blob providers and complete rewrite loops, actual root
setup/lease issuance, irreversible accounting and final cleanup/gate closure.
No source or runtime change is made by this proposal.

The remaining cryptographic interfaces must bind actual inputs and outputs:

- Canonical envelope decoding and the real signing-preimage Keccak bind
  transaction fields to the signed transaction; sender recovery uses a
  real secp256k1 signature interface with the selected encoding rules.
- Authorization recovery binds each exact chain/address/nonce signing
  preimage to its recovered authority. Actual account code/nonce checks
  and irreversible writes still belong to preparation, not signature
  recovery itself.
- Code/delegation changes bind actual bytes and manifests to their code
  hashes. A VM code-owner label does not authenticate those bytes or
  become an RLP account field.
- Account/storage openings and block/transaction commitments bind these
  raw histories and admitted lists to the actual roots. Epoch labels
  remain VM bindings; no private hash predicate replaces authentication.

The first implementation should consume exact owned post-prepayment prepared
authority and ledger, bind actual frame allocation and incoming mark, and
launch an ordinary root. It must state that conditional boundary. Closing
the complete transaction requires replacing those assumed inputs with the
real producers above; no prepaid/fees-done bit is an intermediate substitute.
