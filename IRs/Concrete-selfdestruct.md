# SELFDESTRUCT and account lifecycle flags

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

SELFDESTRUCT consumes the top stack word as a beneficiary address and terminates the current frame. The address is the operand modulo 2¹⁶⁰, including when the high 96 bits are nonzero. These finite PermCS components use inline account, warmth, lifecycle and journal histories. They do not fetch another opcode, invoke a resource service, or erase code before transaction finalization.

## Context and account fields

The current context address a and transaction generation g come from authenticated cold-frame field 0x102. Its address occupies bits 0–159, generation bits 160–223, static bit 224, and zeros bits 225–255. SELFDESTRUCT is forbidden in a static context. The beneficiary address is b.

Account namespace 16 follows the [account field contract](Concrete-account-opcodes.md#account-fields): key 0 is balance, key 1 raw code hash, and key 2 is metadata with 64-bit limbs nonce, code handle, code size and existence bit. All fields use owner equal to the 160-bit address and generation g. Balance arithmetic is modulo 2²⁵⁶. Let Bₐ and Bᵦ denote balances, and Nᵦ, Sᵦ and Eᵦ the beneficiary's nonce, code size and existence bit. Define empty(b) by Bᵦ = Nᵦ = Sᵦ = 0. An absent account has Eᵦ = 0 and canonical zero fields; an existing empty account has Eᵦ = 1 and the same empty predicate.

The account and code declarations must authenticate these fields. An existence bit does not replace the empty-account predicate. Source nonce/code/hash fields are neither read nor changed by these components. Recipient nonce, code handle and code size are preserved even when its existence bit changes.

## Balance transition

For b ≠ a and Bₐ ≠ 0, the new balances are Bₐ′ = 0 and Bᵦ′ = Bᵦ + Bₐ modulo 2²⁵⁶. A previously absent beneficiary becomes existent. If Bₐ = 0, no balance or existence field changes.

For b = a, a contract not created in this transaction keeps its balance. A contract created in this transaction clears its balance, burning it. Only transaction-created accounts acquire a destruction mark. Repeated SELFDESTRUCT after another call can transfer or burn newly received funds, while an existing destruction mark is retained without another mark journal entry. This follows [EIP-6780](https://eips.ethereum.org/EIPS/eip-6780). Deletion is deferred: no component clears nonce, code, storage or the account's existence bit. No SELFDESTRUCT refund is added.

## Gas and warmth

The exact gas price is 5000 + (0 if b is warm, otherwise 2600) + (25000 if Bₐ ≠ 0 and empty(b), otherwise 0). There is no 100-gas warm-access fee for SELFDESTRUCT. The 25000 surcharge also applies to an existing empty beneficiary when the transferred amount is nonzero.

Warmth uses namespace 14, owner b, generation g, key zero. Successful cold access sets its word from zero to one and appends undo kind 14 with previous value zero. A warm access retains one. For b = a, a nonzero Bₐ already proves the account is nonempty; when Bₐ = 0 the surcharge is disabled. The self-beneficiary body therefore omits recipient balance and metadata ports entirely.

Gas fits 32 bits under the strict initial-frame ceiling 2³², stack height fits 11 bits and must satisfy 1 ≤ h ≤ 1024, and carried paid memory fits 21 bits. The price is subtracted immediately. No memory expansion is required.

## Lifecycle fields

Lifecycle namespace 22 has owner equal to the 160-bit account address, generation g, and the following 256-bit keys. Every value is the word zero or one, with three zero high limbs and high 63 bits zero in the low limb.

| Key | Meaning | Rollback behavior |
|---:|---|---|
| 0 | Created in this transaction | Future creation protocol journals changes |
| 1 | Marked for destruction at transaction commit | SELFDESTRUCT journals only zero-to-one changes |
| 2 | Touched for empty-account deletion | Journals only zero-to-one changes |
| 3 | Sticky RIPEMD160-address touch | Never journaled or restored by rollback |

Transaction admission starts these flags at zero. Creation must set key 0 before initialization-code execution, including the transaction-creation entry path. SELFDESTRUCT reads key 0 and sets key 1 only for a created account. The invariant destroyed(a) ⇒ created(a), and authentication of creation and address/context lifetimes, belong to the creation/transaction producer.

## Zero-value empty-account touch

A zero-balance SELFDESTRUCT to a distinct existing empty beneficiary must preserve the [EIP-161](https://eips.ethereum.org/EIPS/eip-161#specification) touch needed for empty-account deletion. Its predicate is b ≠ a, Bₐ = 0, empty(b) and Eᵦ = 1. The rare conformation authenticates all beneficiary fields in this predicate and sets namespace 22 key 2 to one. It appends undo entry for namespace 22/key 2 only when that bit was zero. An absent beneficiary remains absent and is not materialized as an empty account.

The ordinary distinct-beneficiary body rejects this predicate, including when key 2 is already one. It authenticates beneficiary balance and metadata even on zero transfers so it cannot bypass the rare case using guessed emptiness. The zero-value rare body handles repeated touches without duplicate journal entries. It needs no balance or existence writes. Positive transfers normally leave the beneficiary nonempty; the modular-wrap case below handles the exception.

### Positive modular-wrap touch

A positive transfer can wrap an arbitrary admitted 256-bit balance to zero.
The positive-wrap conformation checks b ≠ a, Bₐ ≠ 0, Bᵦ′ = (Bᵦ + Bₐ) mod 2²⁵⁶ = 0,
Nᵦ = Sᵦ = 0 and Eᵦ = 1. It performs both balance writes and marks key 2,
appending undo entry for namespace 22/key 2 only when the old bit was zero. No bound on total supply
or recipient addition is added to the local contract. Since Bₐ ≠ 0 and the
sum wraps to zero, the previous beneficiary balance is nonzero; its existing
account metadata is preserved. The old existence-undo slot instead stores
the touched-bit undo, keeping the maximum at five journal entries.

The ordinary distinct body rejects both the zero-value touch predicate and
this positive-wrap predicate. Its gas surcharge uses the old account state:
the positive-wrap beneficiary was not empty before the transfer, so it pays
no 25000 new-account surcharge. Repeated markers require no duplicate undo.

The positive-wrap conformation has no key-3 ports, even for address 3.
[Geth's positive AddBalance path](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/state_object.go#L485-L502)
records a balance change; its special touch path is entered only for a zero
amount. Thus funding an existing-empty address 3, wrapping it to zero in a
nested scope and then reverting both scopes restores the original E1-empty
account without leaking a sticky deletion marker.

The self-beneficiary body relies on the admitted running-account invariant: the current account has code or a nonzero nonce, including nonce initialization before constructor execution. A created self-beneficiary already receives the destruction mark.

### Address 3 consensus exception

For the [zero-value touch](#zero-value-empty-account-touch) with b = 3, key 3 is also set to one. This sticky bit is not appended to the journal. Other addresses have inactive, cancelling key-3 port pairs. The exception matches the historical RIPEMD160 touch retained by [Geth's touchChange/ripemdMagic](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/journal.go#L380-L397).

Ancestor rollback restores ordinary key 2 but retains key 3. Root failure must also retain key 3. Every owned lifecycle journal producer is restricted to keys 0, 1 and 2; none may produce an undo entry for namespace 22 entry for key 3. This is an invariant of the owned append protocol, not a new runtime permissions mechanism. A generic namespace 22 undo reader is safe only together with that invariant. After this transaction's deletion decision, the next transaction uses a fresh generation with flags initialized to zero.

## Journal layout

The ordinary distinct body has five possible undo entries, compacted without gaps from the incoming channel flag 21 head: cold beneficiary warmth, sender balance, beneficiary balance, beneficiary existence metadata, and source destruction mark. Only actual changes append entries. The self-beneficiary body has at most three: warmth, balance burn, and destruction mark. The zero-value empty-touch body has at most three: warmth, beneficiary touched bit, and source destruction mark. The positive-wrap body has at most five: warmth, both balances, beneficiary touched bit and source destruction mark. Sticky key 3 contributes none.

Each entry uses three cells in namespaces 8, 9 and 10, owner run, at one trail index. They store undo header, full key and previous value. All three prior values are literal zero by the [zero-tail invariant](Concrete-journal-zero.md#zero-tail-invariant), at their actual common prior timestamp, including when rollback makes the index reusable. The header packs 160-bit address, 32-bit kind and 64-bit generation. Kind 16 restores account fields, kind 14 warmth, and kind 22 lifecycle keys. Every active entry advances its three timestamps to the opcode clock and checks trail-index overflow. The final head advances by exactly the number of changed fields.

Rollback must admit precisely the intended mutable kinds, including 16 and 22, without admitting immutable namespace 15 or unrelated namespaces 18 and 19. A source account's metadata and code remain unchanged until root deletion, so later calls and repeat SELFDESTRUCT observe the intended intermediate account state.

## Terminal and exceptional transitions

A successful component emits halt channel flag 16, status zero, exact remaining gas and empty return data, at input clock + 1. No next-instruction word or dispatch guess is consumed.

One shared pessimistic body admits only a real stack, static-context or gas failure. It authenticates every operand and account field needed to establish its dynamic price. On failure it preserves account fields, warmth and lifecycle values, and emits shared fault control 65536 with zero gas and the old PC, height and paid extent. Read timestamps can advance without changing values. It has no lifecycle or journal ports. Sufficient gas and a writable valid stack cannot use this body to manufacture an exceptional transition.

## Finalization boundary

Root finalization must delete an account when destroyed = 1, or when (touched = 1 or sticky = 1) and its final balance, nonce and code size are all zero. It must authenticate final account/lifecycle records, retain sticky flags across root failure, and leave other accounts' code/storage intact. Account deletion and root authentication are not performed by these opcode components. The lightweight Frames/Resources balance/lifecycle reference and its future equivalence statement must include the touched/sticky finalization contract; uniform snapshot rollback is insufficient.

## Physical components and costs

| Conformation | Meaning | Boolean rows |
|---:|---|---:|
| 1 | Self-beneficiary | 3,357 |
| 2 | Ordinary distinct beneficiary | 6,829 |
| 3 | Zero-balance, distinct existing-empty touch | 3,978 |
| 4 | Positive transfer wrapping to an existing empty beneficiary | 6,633 |
| 0 | Shared real-failure body | 1,958 |

There are five physical IDs, independent of warm/cold, created/destroyed and balance combinations. The distinct body includes a real 256-bit balance addition and up to five compacted undo writes; it does not use an opaque transfer predicate. The longest tuple is fifteen words. No account service, new invalid-opcode component, memory-copy loop or cryptographic helper is added.

## Physical input layout

| Words | Meaning |
|---|---|
| 0–7 | Run, frame, code, clock, PC, gas, height and code size |
| 8–11 | Beneficiary EVM word |
| 12–15 | Context field 0x102 |
| 16–19, 20–23, 24–27 | Sender balance, beneficiary balance and beneficiary metadata |
| 28–87 | Reserved journal-value slots; ignored |
| 88–93 | Previous beneficiary-stack, context, sender-balance, beneficiary-balance, metadata and warmth timestamps |
| 94–98 | Warm bit, created timestamp/bit, destroyed timestamp/bit |
| 99–103 | Common previous timestamp for each potential journal entry |
| 104–105 | Journal head and paid memory extent |
| 106–109 | Ordinary touched timestamp/bit and sticky touched timestamp/bit |
| 110 | Previous journal frontier for successful bodies; shared real-failure body is unchanged |

The [zero-tail journal invariant](Concrete-journal-zero.md#zero-tail-invariant) supplies literal-zero append values at real prior timestamps. Reserved old-value slots do not constrain those histories. Unused fields are pruned by compilation. For either rare touch conformation, journal group 3 holds the touched-key undo instead of an account-metadata undo. The positive-wrap conformation ignores the sticky timestamp/bit entirely.

## Refinement statement and composition boundary

The intended local statement is: given authenticated context/account fields, valid warmth and lifecycle initialization, an admitted running-account state, and exclusive ownership of the journal and these field protocols, the components implement exactly the balance, gas, warmth, lifecycle and terminal transitions above. Journal rollback restores changed fields and ordinary touches; the address-3 sticky touch survives. Code/storage deletion occurs only at authenticated transaction finalization.

Actual matrix/witness execution covers the 49 previous entry paths and 48 positive-wrap combinations across created/destroyed, cold/warm, old touched bits and address 3/ordinary beneficiaries. The ordinary, zero-touch and pessimistic bodies reject a valid positive-wrap case; the new body rejects malformed wrap predicates. Five actual undo entries restore and reuse all fifteen journal cells. A two-scope funding/wrap/rollback execution restores the original existing-empty address 3 with key 2 zero and no sticky key-3 visit. These are executed kernel/resource checks, not a general refinement proof.

[Creation launch](Concrete-creation-launch.md) initializes the transaction-created
marker. [Account traversal](Concrete-trie-account-traversal.md) and its
[account terminals](Concrete-trie-account-value.md) apply lifecycle-dependent
final deletion and bind the account roots. Root admission supplies the initial
message boundary. These interfaces are implemented; proving their invariants
and their composition with SELFDESTRUCT remains part of semantic refinement.
