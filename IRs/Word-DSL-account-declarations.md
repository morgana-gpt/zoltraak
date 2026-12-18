# Fixed account-resource profiles

## Level and fixed keys

This direct word-DSL family initializes and closes raw account execution
histories. Account operations still access these histories inline; there
is no separate read/write service. The family has six bodies: batches of
one or sixteen owners for each of the following fixed profiles.

| Kind | Scope | Literal keys and payloads |
| --- | --- | --- |
| 16 | Block-state scope zero | 0: balance; 1: code-hash field; 2: packed metadata |
| 14 | Fresh transaction scope | 0: canonical account-warmth bit |
| 22 | Fresh transaction scope | 0: created; 1: destroyed; 2: empty-account touch; 3: sticky RIPEMD touch |

An owner retains its full 160-bit address. Balance and code hash retain
all four 64-bit limbs. Current accounts remain continuous across the whole
combined execution; changing transaction scope or run does not initialize
kind 16 again. The account's persistent epoch is part of its metadata,
not the scope of its kind-16 histories.

## Raw account fields and VM bindings

A **raw account state** has separately named real account fields and VM
bindings. Real fields are balance, code hash, nonce and existence. Existence
describes account presence, not the empty-account predicate. VM bindings
are code owner, original full code-object length and persistent epoch.
Code-owner and epoch labels are not Ethereum RLP account fields. Storage
root authentication is a separate binding to the active owner/epoch.

The thirteen scalar fact words are
`[balance0, balance1, balance2, balance3, hash0, hash1, hash2, hash3, nonce, code_owner, full_code_size, exists, persistent_epoch]`.
Actual key-2 history uses only four words:
`[nonce, code_owner, full_code_size XOR exists·2^32, persistent_epoch]`.
The packed metadata is an affine port view, without another four-word
advice vector.

The source checks the original full 64-bit code-size input is at most
24576 before constructing this packed view. It does not truncate a large
length before checking the bound. Both existence flags are canonical
whole-word bits. Nonce, code owner and persistent epoch retain their full
64-bit widths.

The owned fact-admission helper additionally checks the internal canonical
account conventions. An absent raw account has zero balance, nonce, code
hash, code owner and code size, together with its separately authorized
empty-storage epoch. An existing empty-code account instead has code
owner/size zero and the distinct Keccak(empty) code hash. The absent hash
zero is an internal absence marker, not a claim that Keccak(empty) = 0.
One nonempty immutable code owner cannot have two different admitted
size/hash bindings. These checks do not authenticate the actual bytes.

## Unique profile authority

Channel 101, fact family 4, carries these three owned record types. Each
fact is consumed once by one owner row. Its authority covers the complete
fixed key set, so there is no per-key sorting advice, cursor or anchor.

The current-account record is
`[101, 4, 16, run, owner_low, owner_middle, owner_high, initial_clock, final_clock, initial_fields13, final_fields13]`.
It is a raw execution-boundary fact, not an RLP account encoding or a
final authenticated-world fact. The source emits the initial histories
for keys 0/1/2 at initial clock and consumes their three actual final
histories. Each final timestamp is private and independently checked;
balance, code hash and metadata need not share a final access time.

Admission must issue one current profile per owner in the whole combined
execution, independently of run labels. Otherwise two independently
authorized initializations could branch the same scope-zero histories.
The source consumes one owned fact per row, while the admission helper
rejects duplicate owners. No foreign component may mint this fact family.

## Account warmth

The warmth authority is
`[101, 4, 14, run, owner_low, owner_middle, owner_high, transaction_scope, initial_clock, final_clock, initial_warm]`.
Initial warmth is derived from the complete prepared account-warm set,
including protocol-mandated initial members. Both true and false facts
for requested owners come from that set; an omitted positive membership
cannot authorize a cold bit.

The source emits the key-zero initial bit and consumes the actual private
final bit. Both are canonical, with literal-zero upper value limbs.
Rollback may change warmth, so no unconditional monotonicity is imposed.
The 31-bit transaction scope is checked once per batch and remains
separate from the combined execution run and the persistent account epoch.

## Lifecycle

The lifecycle authority is
`[101, 4, 22, run, owner_low, owner_middle, owner_high, transaction_scope, initial_clock, final_clock]`.
It contains no final-value hints. The source emits zero for all four
literal keys and consumes four actual private canonical final bits, each
at its own final timestamp. Transaction creation must write the created
marker through its real producer before constructor execution; admission
does not silently start that marker at one.

Valid producers and undo components must preserve the lifecycle contract:
destroyed accounts were created in the transaction; sticky RIPEMD touch
is only produced in its permitted address/touch case and is never journaled
or restored. Matching zero/final endpoints alone does not establish these
writer rules. They remain obligations of the owned client program.

## Checks in the source and at admission

Every source row checks owner high < 2^32 and initial clock ≤ every actual
final cell timestamp ≤ final clock. Warmth/lifecycle batches check scope
< 2^31. Sources check every represented initial/final bit and both original
full code-size bounds. Thus these widths and clocks are not inferred from
names or trusted annotations.

`dsl::word::accounts::from_admitted` takes one `ExecutionBoundary` and
separate `TransactionBoundary` records. The execution supplies one run;
transactions supply fresh scope labels and ordered clock intervals. The
Rust `RealAccountFields` and `VmBindings` types keep real fields distinct
from VM labels. The helper derives facts, checks owner/profile uniqueness,
and computes account-warm membership. It accepts no lifecycle final values.

Supply the entire combined execution in one invocation, rather than
overlapping subsets. Current profiles are unique per owner/scope zero;
warmth and lifecycle profiles are unique per owner/transaction scope.
Transaction labels must not repeat in that execution.

Actual account-state authentication, code preimage/manifest authentication,
and the active-storage-root binding to the owner's epoch remain external.
Real account nonces must be admitted without truncation into their stated
64-bit representation. Neither code-owner nor epoch labels are recovered
from RLP by pretending that RLP stores them.

## Allocator and transaction settlement obligations

Channel-27 allocation must have one canonical nonrollback ownership stream
across the combined block, or explicitly admitted globally disjoint ranges.
Resource-owner and epoch histories do not include run, so changing a run
label cannot reset freshness. A fresh label is not a restored epoch plus
one. Endpoint distinctness cannot establish allocator history, including
labels allocated and later discarded by rollback. No allocator primitive
is added by these providers.

An explicit settlement transition is required before the next transaction.
It must be authorized by the actual root completion and postrollback
account/lifecycle histories, with coverage of every owner requiring
cleanup. Apply the repository's selected-fork deletion predicate, then
write a deleted account as balance zero, code hash zero, and metadata
`[0, 0, 0, fresh_persistent_epoch]`. Mint that epoch from the canonical
nonrollback allocator and authorize its zero storage initialization.
The next original-value snapshot must read the settled epoch.

Raw current-account fields need not equal the final RLP leaf while this
settlement is pending. Retired/orphan epochs still close their raw
histories but are not equated to active-world trie storage. Root completion,
settlement coverage, allocation and zero-epoch authorization have not been
replaced by a caller-chosen deletion flag or a hash predicate. Settlement
request/completion channel IDs remain unassigned at this checkpoint.
The proposed ownership and coverage protocol is specified in
[Transaction settlement](Word-DSL-transaction-settlement-plan.md); it is
still a design pending review and implementation.

## Compiled sizes

| Profile | Batch one primary/images | Batch sixteen primary/images | Linked image words, one/sixteen |
| --- | ---: | ---: | ---: |
| Current accounts | 43 / 49 | 643 / 784 | 63 / 1008 |
| Account warmth | 12 / 22 | 132 / 307 | 28 / 403 |
| Lifecycle | 23 / 58 | 308 / 883 | 76 / 1171 |

Images include the stated word chiplet ports; linked totals add two
compressed permutation words per tuple. Shared run/scope/clock inputs are
amortized across a batch. No packed-metadata duplicate or key-order advice
is counted. These are actual compiled u64 layouts, not a timing claim.

## Provider-only validation

All six bodies pass Lean checking/export and one complete 71,296-byte WHIR
proof with seventeen owners and two transaction scopes. This checkpoint
uses unchanged initial/final fields and coincident history endpoints.
It verifies profile fact binding, metadata construction and the stated
constraints; there is no published actual account transition client yet.

Nineteen admission controls, thirty-six source owner/scope/bit/size/time
controls and six fresh forged-proof controls reject. The latter include
locally valid fabricated epochs/final fields, duplicate owners attempting
to reuse one fact, wrong warmth membership, a changed lifecycle scope and
missing lifecycle authority. All three profile kinds are exercised in both
owner batch sizes. No account, warmth or lifecycle history endpoint remains
external in the positive unchanged-data proof.

Actual account execution, journal-producer composition, settlement,
allocator actions, RLP/state-root authentication, signatures and full-block
execution remain outside this provider-only evidence. No formal Lean
equivalence theorem is claimed.
