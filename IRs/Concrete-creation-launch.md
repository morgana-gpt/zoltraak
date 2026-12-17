# Creation target resolution and constructor launch

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Resolved creation request

A **resolved creation request** is a creation whose
[creator precheck](Concrete-creation-entry.md#definition-1-creator-precheck)
has succeeded and whose initcode resource and target address have been bound
by the code/address client. Its 33-word channel flag 49 record is

`[49, run, ticket, clock, opcode, parentFrame, parentCode, resumePC, parentGas, postHeight, codeSize, parentPaid, cachedDispatch, context0, context1, context2, context3, value0, value1, value2, value3, salt0, salt1, salt2, salt3, initOffset, initLength, oldCreatorNonce, parentDepth, initCodeHandle, target0, target1, targetTop32]`.

Fields 1–28 retain the
[admitted creation](Concrete-creation-entry.md#definition-6-admitted-creation).
The client appends the immutable initcode handle and the low-first 160-bit
target address. Creator nonce increment has already happened. The parent frame
remains paused, with an authenticated zero in its reserved result slot at the
original opcode ticket. Initcode price and memory expansion have been paid.

The [target-entry circuits](../ZoltraakEVM/ZkEvm/Circuit/CreationEntry.lean)
consume this request and perform actual inline account, warmth, lifecycle,
journal and frame-history operations. They contain no hash computation or
whole-state semantic predicate. Address derivation and binding the initcode
image are obligations of the preceding client, not private entry witnesses.

## Definition 2. Target collision

A **target collision** is determined from the actual target account records:
namespace 16 key 2 contains metadata `[nonce64, codeHandle64, codeSize64, exists]`,
and key 1 contains the full raw code hash. With H₀=Keccak256(empty), collision is

`nonce≠0 ∨ (rawCodeHash≠0 ∧ rawCodeHash≠H₀)`.

The code size is not substituted for this raw-hash condition. No assumption
that hash 0 or hashH₀ implies a zero cached code handle/size is introduced.
The target and transaction generation select these authenticated KV histories.
Every active prior timestamp is strictly below the request's stage clock.

The target may equal the creator. In that case the creator precheck has
already made its nonce nonzero, so the actual target metadata forces
collision. Successful local conformations also reject this alias explicitly,
preventing duplicate creator/target balance visits. This is a local resource
condition justified by the nonce protocol, not a cryptographic inequality
assumption about the derived address.

## Definition 3. Target warming and child mark

**Target warming** reads namespace 14, target owner, transaction generation,
key zero, whose value is the Boolean warm bit. It writes one at the stage
clock on every path, including collision.

Let t be the incoming journal head and c=1−oldWarm. A cold target appends one
namespace 14 undo entry at index t and advances the head to t+c. A warm target
uses exact cancelling undo-cell pairs and appends nothing. The **child mark**
is t+c: it lies after target warming and after the earlier creator-nonce undo.
Account initialization and value-transfer undo entries follow this mark.

A constructor failure must roll back only to this child mark. It preserves
the creator nonce increment and target warmth, while undoing initialization
and transfer. An ancestor checkpoint preceding the corresponding entries may
also undo the nonce and warmth. Journal header, key and previous-value cells
share a timestamp and are declared/visited together throughout this protocol.

## Definition 4. Collision completion

A **collision completion** consumes a colliding request, warms the target,
and leaves all target account, balance and lifecycle values unchanged. It
allocates no child, writes no result slot and creates no child checkpoint.
It clears the parent's returndata descriptor `0x101` and RETURNDATASIZE `0x3d`
at the stage clock, preserving the already-reserved zero result.

For remaining gas g=parentGas, the retained parent gas is floor(g/64). The
forwarded g−floor(g/64) is burnt by the collision. Execution resumes at
stageClock+1 using the saved parent PC, height, paid extent and dispatch.
A cached undefined successor uses shared fault dispatch 65536 with gas zero.
The creator nonce and target warmth are retained through this completion.

## Definition 5. Target initialization

**Target initialization** applies only when
[collision](#definition-2-target-collision) is false. It sets nonce 1 and
exists 1 while treating an existing and absent account separately:

* For an existing target, it preserves the actual current code handle, code
  size and raw code hash. Constructor execution uses its separate initcode
  image; it does not replace the target's existing code image at entry.
* For an absent target, it initializes code handle 0, size 0 and raw hashH₀.
  The authenticated absent-account contract supplies prior zero balance,
  metadata/code fields and raw hash. That contract remains a root boundary
  obligation, not a cryptographic implication from the collision predicate.

Initialization preserves the target balance and all target storage. It
introduces no storage-clearing loop or storage epoch. Namespace 22 key zero,
the transaction-created marker, becomes one; other lifecycle markers remain
untouched.

Exactly one metadata undo is appended, because the previous nonce is zero
and the initialized nonce is one. A raw-hash undo is appended only when absent
initialization changes that value. A created-marker undo is appended only when
its previous Boolean value was zero. Existing code fields and hashes remain
unchanged even for unusual authenticated states in which the collision
predicate allows them. Later nonempty runtime-code installation must read and
replace their actual current values; empty runtime-code return skips SetCode.

## Definition 6. Value transfer and compact undo suffix

A **creation value transfer** is selected exactly when the full creation
value is nonzero. It reads the actual creator and target balances, checks
creatorBalance≥value, subtracts value from the creator and adds it to the
target modulo 2²⁵⁶. Both balance updates have ordinary namespace 16 undo
entries. There is no total-supply or reduced-balance-width assumption.
The plain conformation requires value zero and performs no balance visits.

The initialized nonce 1 makes the target nonempty even if modular addition
wraps its balance to zero. No touched-empty marker or sticky special-address
marker is added. A prefunded existing target retains its preexisting balance
before any transfer.

All used undo indices are compacted, with no holes:

| Entry | Index | Active condition |
| --- | --- | --- |
| Target warmth | t | Previously cold. |
| Target metadata | childMark | Successful initialization. |
| Target raw hash | childMark+1 | Absent initialization changes raw hash. |
| Target created marker | Previous index plus active hash undo | Created marker changes. |
| Creator balance | After metadata/hash/created entries | Nonzero transfer. |
| Target balance | Creator-balance index plus one | Nonzero transfer. |

Each entry stores its namespace-qualified owner/generation header, key word
and complete previous value in namespaces 8/9/10. Every active append checks
its index increment and previous coupled timestamp. Inactive slots send and
receive identical records; they cannot create a second active visit to an
aliased key. The final head is t plus the number of actual appends, at most 6.

## Definition 7. Empty constructor completion

An **empty constructor completion** has initLength=0. It performs target
initialization and any value transfer, writes 160-bit target as a zero-extended
256-bit word over the parent's exact reserved zero result, and clears parent
returndata. The result's incoming timestamp is the original opcode ticket;
its outgoing timestamp is the stage clock.

No child frame, code handle or allocator token is used. No runtime code is
deposited, and existing code fields follow
[target initialization](#definition-5-target-initialization). The parent
retains all g remaining gas, equivalent to forwarding and refunding all
unused constructor gas. If its saved successor is undefined, these completed
creation effects and the target result still occur before shared fault
resumption with gas zero. The stage cannot discard them just because the
following opcode is undefined.

## Definition 8. Entered constructor frame

An **entered constructor frame** has initLength>0 and uses initCodeHandle as
its execution code owner. The loader's snapshot RAM under that handle remains
live for the whole program. The frame therefore allocates a different fresh
resource owner from global token `[27, nextOwner]`; it does not reuse the
initcode handle as the child's stack/RAM owner. Zero, allocator wrap, parent
alias and initcode-owner alias are rejected locally. Global allocator
freshness applies across all runs and resource allocations.

Gas splits as childGas=g−floor(g/64), retainedGas=floor(g/64). There is no
stipend or deferred memory allowance. The first raw initcode word is read
inline from namespace 5, word index 0. Its first byte is fixed-position wiring.
A defined byte is emitted directly as dispatch; an undefined byte selects
65536 and zero child gas without another conformation ID.

The emitted child execution control has PC 1, height 0, paid extent 0,
code owner initCodeHandle and code size initLength. Parent execution control
stays suspended. The constructor token is `[25, run, childFrame, 1]`; CALL tokens
have kind 0 through zero padding and cannot consume this kind 1 token.

The child RAM and stack have the same scratch declaration demands and final
size/timestamp promises used by CALL entry. A separate cold namespace 4
declaration has exclusive key limit `0x113`. Thirteen initially-zero cold
fields are populated at the stage clock:

| Key | Child value |
| --- | --- |
| `0x30` | ADDRESS/storage owner: 160-bit target. |
| `0x33` | CALLER: 160-bit creator address. |
| `0x34` | Full creation value. |
| `0x36`, `0x3d` | Zero calldata and returndata lengths. |
| `0x100`, `0x101` | Empty calldata/returndata descriptors. |
| `0x102` | Target 160, transaction 64-bit generation, static 0, upper zeros. |
| `0x103` | Refund zero. |
| `0x104` | Parent depth plus one. |
| `0x110` | `[parentFrame, parentCode, codeSize, resumePC]`. |
| `0x111` | `[retainedGas, postHeight, parentPaid, cachedDispatch]`. |
| `0x112` | `[0, 0, childMark, 1]`, with constructor continuation kind 1. |

Parent returndata remains paused until the constructor return consumer
replaces it. The parent's reserved result stays zero while the child runs.
Child return/deployment must use the constructor continuation, preserve the
current nonce when installing code, handle refund/returndata and either commit
or roll back to childMark. Those consumers are separate from target entry.

## Component layout, cost and boundaries

The factory `creationEntryWorkers` supplies five IDs: one collision body and
plain/transfer bodies for empty/entered constructors. All use 156 physical
64-bit input carriers; unused portions are pruned by compilation.

| Physical words | Meaning |
| --- | --- |
| 0–31 | Resolved request payload, excluding channel flag 49. |
| 32–35, 36–39 | Target metadata and raw code hash. |
| 40, 41–43 | Warm bit; metadata/hash/warmth timestamps. |
| 44 | Incoming trail head. |
| 45–116 | Six potential previous header/key/value triples. |
| 117–122 | Their coupled timestamps. |
| 123–124 | Previous created bit and timestamp. |
| 125–129, 130–134 | Creator/target balance limbs and timestamps. |
| 135–139, 140–144 | Previous parent returndata descriptor/size and timestamps. |
| 145 | Fresh child owner. |
| 146–148 | Child RAM word bound, stack bound and final declaration clock. |
| 149–153 | First initcode word and timestamp. |
| 154 | Unused former first-child-dispatch slot; pruned from the component witness. |
| 155 | Previous journal frontier, checked against the authenticated stage clock. |

The target's top address limb has 32 bits; existence/warmth/created values are
Boolean. Child RAM bounds have 21 bits, stack bounds 11 bits and are at most 1024.
The longest tuple is the 33-word request, below the catalogue-wide bound 52.
All mutable resource operations are inline ports; no read/write service or
native cryptographic call is introduced.

The root/client must authenticate the account records and absent-state
contract, bind the target and initcode image, initialize the allocator and
journal, supply the once-only empty code/property anchor and close every
resource history. Controls include every possible emitted payload and kind,
not merely installed component IDs. Constructor execution uses the ordinary
opcode bodies, and [constructor return](Concrete-creation-return.md) implements
runtime validation, deposit and parent resumption. Root code authentication
remains a separate boundary. The refinement statement to prove equates owned complete traces with
the collision, initialization, transfer and constructor transitions defined
above, including the two checkpoint regions. No Lean refinement or ownership
proof is claimed by this concrete implementation.

| Component | Boolean rows | Sent/received tuples |
| --- | ---: | ---: |
| `creation_target_collision` | 2170 | 10 / 10 |
| `creation_target_empty_plain` | 5510 | 21 / 21 |
| `creation_target_empty_transfer` | 6410 | 29 / 29 |
| `creation_target_entered_plain` | 5969 | 37 / 33 |
| `creation_target_entered_transfer` | 6869 | 45 / 41 |

Focused actual matrix executions cover absent initialization, prefunded
existing targets, preservation of an existing code handle 777/size 99/rawhash 0,
modular balance wrap without a touched marker, empty completion followed by
shared fault, entered construction, undefined first initcode byte, creator
alias collision, and nonempty raw-hash collision with code size zero. Child
RAM/stack/cold demands and actual compacted journal declarations close their
complete permutation boundaries. Actual `revert_word` suffixes restore account
initialization/transfer while retaining warmth at a child mark, or restore
warmth at an earlier ancestor mark. Malformed local branches, timestamps,
encodings, allocator values and owner aliases are rejected.

The focused rollback executions supply their rollback cursors as explicit
frame-manager boundaries and retain the corresponding head/completion
handoff for the return consumer. They do not claim that a complete constructor
launch/execution/return path is already integrated. Account authentication and
the preceding code/address client likewise remain the stated entry boundary.
