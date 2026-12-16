# Public account-root binding

These two components connect independently fixed public account-trie roots
to the [account traversal](Concrete-trie-account-traversal.md). They create
one root obligation whose real account/storage subprogram must close. They
add no trie verifier predicate, hash implementation or resource-read service.

## Definition 1. Public root claim

A **public root claim** is the eleven-word incoming packet

`[100, run, generation, oldRoot4, newRoot4]`.

The enclosing verifier fixes this packet independently of the witness. Root
digests are numeric 256-bit word values in four low-first limbs, using the same
encoding as [account-root work](Concrete-trie-account-traversal.md#definition-1-account-root-work).
Run/generation agree with the owned [message authorization (channel flag 89)](Concrete-root-admission.md#definition-2-message-authorization-channel-flag-89).
The verifier must not admit an additional arbitrary trie work (channel flag 81) as a substitute
for this packet.

OldRoot is the account state AFTER the transaction prelude and BEFORE the
message's value/creation/touch effects. NewRoot is the actual final account
state after execution, [root settlement](Concrete-root-settlement.md) and
account lifecycle cleanup. Sender nonce/authorization/prepared warmth
effects precede the message's checkpoint 0.

Success, REVERT and fault use this same contract. A failed message does not
select oldRoot as its answer by a status bit: rollback and any retained
lifecycle effects must supply the actual final histories to the traversal.
The output/log binder separately consumes the genuine settled result.

## Definition 2. Root work and private selection

Each component consumes one public root claim and emits exactly one
[trie work (channel flag 81)](Concrete-trie-work.md#definition-3-work-message). Its context is

`[run, 1, 0, 0, 0, generation, 0, 0, 0, 0, 0, count, firstSuffix[4], lastSuffix[4]]`.

Role 1 means account traversal. ScopeOwner is canonical 0, depth is 0 and the
prefix is 0. ScopeOwner is not the address owning an account KV record.
Both cursors are `[1, 0, 0, 2, digest[4]]`, using oldRoot and newRoot respectively.
The literal 2 permits root opening under the existing trie protocol.

`root_state_empty` has literal count 0 and zero suffixes. The unchanged
frontier closes only equal root digests. It cannot hide a changed root or
discard actual execution resource endpoints.

`root_state_selected` has a positive 32-bit count and private first/last
secure-address suffixes. Actual address hashing, path order, child splitting,
terminal binding and recursive storage work belong to the existing traversal.
The count/suffixes select work; they are not trusted account hash advice.
Private high count bits are discarded before the canonical 32-bit port; they
cannot alter the public claim or the emitted work.

The selected set must cover the actual account/lifecycle/storage histories
used by execution. After composition, the account coordinator's incoming
trie work (channel flag 81) is an internal message. Its allocator, genuine code-manifest histories
and execution KV endpoints retain their documented interfaces until their
real producers/consumers are composed.

## Definition 3. Ownership and resource cost

The enclosing composition owns the public 100 interface and root trie work (channel flag 81)
production for this run/generation. Other families cannot forge a public
claim, inject a second root obligation, discard it or impersonate an
account/storage terminal. Descendant trie work (channel flag 81) messages remain owned by the
existing traversal protocol. No runtime permission primitive is added.

The empty component takes ten scalar inputs: run,generation,oldRoot 4,newRoot 4.
The selected component appends count at 10 and suffixes at 11…14/15…18,
for nineteen inputs. One local positive-count check is its only additional
computation. The longest new message is the existing 37-word trie work (channel flag 81), below
the catalogue's 52-word maximum.

| Component | Inputs | Witness words | Boolean rows | Terms |
|---|---:|---:|---:|---:|
| `root_state_empty` |10|10|0|0|
| `root_state_selected` |19|20|32|126|

The implementation is [RootState.lean](../ZoltraakEVM/ZkEvm/Circuit/RootState.lean).
The focused exporter is
[ExportRootState.lean](../ZoltraakEVM/ExportRootState.lean).

## Definition 4. Refinement statements

Under the documented channel ownership and exact execution-resource boundary,
closing a public root claim requires a valid account/storage traversal from
its exact oldRoot to its exact newRoot. Changing a public run, generation or
root while retaining that traversal leaves unmatched messages. Removing or
duplicating the gate also changes multiplicity and cannot close.

Conversely, each valid existing account traversal with canonical scope 0 and
a selected set of size below 2³² receives its root trie work (channel flag 81) from one of these
two components, without additional hash or parser visits. Full semantic
soundness retains the traversal's Keccak collision qualification and later
refinement obligations. These statements are specification targets; no new
baseline circuit proofs are introduced here.

This binding does not by itself authenticate calldata, environment/history,
initial warmth or transient-resource declarations. Those remain separate
parts of complete admitted-message closure.

## Definition 5. Concrete execution evidence

The full 834-component table closes 26 concrete gate/account/storage traces,
including nested insertion/deletion, account creation/destruction, shared
code manifests, multiple accounts and unchanged empty selections. The emitted
root work equals the account coordinator's actual incoming work verbatim.
Native address/slot/node hashing remains in those actual traces.

Nineteen malformed cases reject through local equations or complete message
matching: changed public run/generation/old/new root; changed gate fields,
count or suffixes; missing/duplicate gate; wrong selection conformation;
noncanonical scope; changed actual current storage; and a changed root with
zero selected accounts. Private high count bits preserve the canonical port.
The account execution's allocator, manifest and KV endpoints are explicit
interfaces here, rather than fabricated upstream execution.

Temporary evidence is `/tmp/evm-root-state-report.json`, with compiled costs
in `/tmp/evm-root-state-full-costs.csv`. No source test files are added.
