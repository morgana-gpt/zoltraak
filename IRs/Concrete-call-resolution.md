# CALL account and code resolution

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

The resolution components are finite Boolean circuits with inline account,
warmth and undo-history ports. They connect [CALL preparation](Concrete-calls.md)
to frame launch. Preparation has already authenticated the stack arguments,
charged memory expansion and cached the parent's successor. Resolution
charges account/value costs and selects executable code. Frame launch then
checks depth/balance, forwards gas and establishes the child checkpoint.

## Prepared CALL packet

A prepared CALL packet is the 33-word channel flag 28 record defined by
[CALL preparation](Concrete-calls.md#definition-3-prepared-call). Its context contains
the storage address, transaction generation and static bit. Its target is the
original 160-bit account address. Requested gas and call amount retain their
complete 256-bit values. Gas, height, paid words and nonempty byte geometry
have the preparation protocol's checked widths.

These are incoming invariants of the owned preparation channel. Resolution
does not repeat their width/opcode checks. It checks newly supplied resource
fields and every active timestamp. This is the same composition principle as
the [copy continuation](Concrete-copy.md#evm-continuation): consuming an owned
message does not permit an unrelated implementation to manufacture it.

## Immutable code properties

Code properties are the memory-namespace 7 word at key zero, owned by a raw
[code handle](Concrete-account-opcodes.md#code-handle). Bits 0–159 contain a
delegation address; bit 160 says whether delegation is present. Other bits
are zero. When delegation is absent the address is canonical zero. Handle
zero has the all-zero property word.

The code loader must bind this word to the exact raw bytes: delegation is
present precisely for a 23-byte `0xef0100 || address` designation. It must
also bind the handle/length/hash to account metadata. A property declaration
alone is not an authenticated code loader. This new producer obligation is
explicit; the resolution components do not scan code on every CALL.

Code properties are immutable for one handle. Updating an account's code
selects a handle whose bytes and properties agree; hash equality alone cannot
identify different raw byte sequences.

## Original account lookup

`call_resolve_target` consumes the prepared packet and the shared journal
head. Let a be the original target, v the call amount, g the gas after memory
charges, and w its authenticated account-warmth bit. The access price is
A(w) = 100 for w = 1 and 2600 for w = 0. Let dead mean balance = nonce = raw
code size = 0. The total charge before any delegated lookup is
A(w) + 9000·[v ≠ 0] + 25000·[opcode = CALL ∧ v ≠ 0 ∧ dead]. CALLCODE's
nonzero amount pays 9000 but never the new-account surcharge. DELEGATECALL
and STATICCALL have zero amount in the prepared packet.

The account data comes from namespace 16 and warmth from namespace 14,
using the context's transaction generation. A balance read is active for CALL with nonzero value, where it determines
the new-account charge, and for zero-value CALL/STATICCALL to an existing
account whose nonce and raw code size are zero, where it determines empty
account touching.
Metadata is authenticated for an active lookup. Code properties are read
only if the charge is affordable and the original address is not a precompile. The finite charge fits 16 bits; gas uses
32-bit arithmetic and an exact affordability comparison.

For an affordable lookup, cold warmth changes to one and appends one kind 14
undo entry at the actual trail head. Warm access appends nothing. The [zero-tail invariant](Concrete-journal-zero.md) supplies zero undo values at
their actual prior timestamps; old-value hints remain reserved and ignored.
Previous head frontier is appended at raw word 73 for the first resolver and
63 for the delegated resolver. Both compare it with authenticated clock 2 and
return the next-clock frontier even when warmth was already one.
The component clears the parent's return descriptor and RETURNDATASIZE after
successful preparation, before entering a child or reporting an account-price
failure. A preparation failure skips these updates and all account accesses.

## Resolved and delegated CALL packets

A resolved CALL packet has channel flag 29 and the original 32 payload words, followed
by executable code handle, executable code size, native bit, an empty-account
touch candidate bit, two zero scratch limbs and the original target metadata's four limbs: 43 words total.
Only the clock, remaining gas and checked failure bit change among the
original fields. The original address/context remain distinct from the
selected executable code. The metadata suffix lets launch authenticate a
recipient-existence update without inventing a different account descriptor.

If the original code has no delegation, the first lookup emits this packet.
The native bit identifies profile addresses 1–17 and 256. A direct native
address takes this route regardless of raw account code, without following
its code property. If preparation or
account pricing failed, it emits a failed packet for the common abort component,
with zero gas and no child allocation. Unused account fields on that failed
branch are not authenticated facts.

An affordable delegated lookup instead emits channel flag 31 with the same layout.
Its three scratch limbs contain the delegated address and its native bit is
zero. `call_resolve_delegate` consumes that packet at the next resource clock.
It authenticates the destination warmth, charges A(w), and appends its own
kind 14 entry exactly when cold and affordable. The second lookup reads the
destination's metadata, selects its raw code, clears the scratch limbs and
emits channel flag 29. It does not read a second delegation property.

A self-delegation therefore authenticates the first lookup's outgoing warmth
one and pays 100 for the second access. The two accesses occur at different
clocks, so there is one active history visit per key per clock. No special
same-address conformation or duplicate history record is needed.

For a delegated precompile target, executable handle and size are zero and
the native bit remains zero. Delegation follows one pointer only; a second
designation is ordinary raw code. These rules, including the extra access
charge, follow [EIP-7702](https://eips.ethereum.org/EIPS/eip-7702#delegation-indicator).

## Empty-account touch candidate

For a resolved packet, field 36 is one exactly when an affordable zero-value
CALL or STATICCALL targets an existing account with zero balance, zero nonce
and zero raw code size. The original account fields, including balance, are
authenticated before setting this bit. Absent accounts and existing accounts
with a nonzero balance have candidate zero. Delegated packets use fields
36–38 for their address; valid designation code has size 23, so those original
accounts are not empty and the second lookup emits candidate zero.

Launch must mark candidate accounts only after successful depth/balance
checks. Its rollbackable namespace 22 key 2 is set after the child checkpoint,
or on the successful empty-code shortcut. This lets finalization implement
[EIP-161](https://eips.ethereum.org/EIPS/eip-161#specification), including touches
from STATICCALL, without adding touch records to ordinary nonempty calls.
A successful zero-value SELFDESTRUCT uses the same rule for its beneficiary.
The candidate does not assume positive transfers cannot wrap: launch also
handles a positive modulo-256 transfer whose resulting balance, nonce and
code size are zero, marking an ordinary reversible touch without the sticky
zero-value exception. Message execution keeps nonzero nonce/code nonempty; created-account deletion
has its separate destroyed flag. Finalization must account for the explicit
RIPEMD160 exception described by the lifecycle protocol.

## Resource ownership and cost

The implementation reserves flags 28 and 31 for incoming requests and every
channel flag 29 packet it can emit, including failure packets and arbitrary conforming
metadata/dispatch payloads. It uses the existing journal-head channel and
namespace 14/16 histories plus code-property namespace 7 and parent cold
fields 0x101/0x3d. There is no runtime permission object or read/write service.
Account warming precedes the child checkpoint, so child rollback retains it.

There are two physical components: the original lookup uses 4,077 Boolean rows,
134 witness words and 11 send/receive tuples; the delegated lookup uses 1,837
rows, 89 witness words and seven send/receive tuples. The longest tuple is
43 words, below the existing library's 52-word maximum. Both components advance
the clock once, with no loops or ordinary pure callees. A call uses one
resolution visit, or two with delegation, and appends at most two warm undo
entries. Preparation, launch and any eventual rollback/copy have their own
reported costs.

## Refinement statement and boundaries

The statement to prove is: from a well-formed owned prepared packet and
account/code/warmth/journal histories satisfying the declared bindings,
accepted linked resolution implements exactly the charges and one-hop code
selection above, preserves unrelated values, and emits the corresponding
resolved or failed packet. The authenticated histories determine the result;
private witness choices cannot change prices, code selection or warmth.

The implementation has executable matrices and witness kernels. Actual
executions cover cold/warm access, dead-account CALL value, CALLCODE value,
native calls, one-hop/self delegation, delegated precompile empty code,
preparation failure and account-price failure. Same-address code/warmth
records connect exactly between the two stages. New malformed warmth or
noncanonical property records are rejected. No proof or example/test theorem
is added.

The code-property producer, authenticated account bindings and whole-program
entry/exit remain required. Frame launch must put its undo mark after these
parent-side warmth writes and before child-side transfers. Root/transaction
finalization must bind or discard the resulting state as appropriate.
