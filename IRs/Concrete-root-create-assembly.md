# Closed admitted root CREATE messages

## Definition 1. Level and public boundary

These are actual concrete PermCS executions: a **component** is a fixed
matrix with ports, and a **visit** is one instance. Five complete admitted
root CREATE messages use the existing 922-component library. No executable
component, protocol, generic interpreter, source test or proof was added.

The **admitted CREATE boundary** starts after transaction nonce,
authorization and warm-set preparation. Its before-world root includes
that prelude; supplied gas is the admitted execution budget. Root depth is
zero and execution is nonstatic. Transaction validation, intrinsic fees,
compressed input commitments and Jaune equivalence remain outside this
literal-message contract.

Each incoming boundary contains only authoritative admitted message `89`,
environment `90`, literal auxiliary/context facts `101`, independently fixed
world roots `100`, and the fresh-owner allocator `27`. Each outgoing boundary
contains only independently fixed public summary `95` and advanced allocator
`27`. There are no logs, hence no `96` events. No raw KV, RAM, input, code,
manifest, journal, cold-frame, settled-result or private continuation packet
is accepted as an external assumption.

All five actual witnesses also pass the maintained typed
[MessageClaim/MessageWitness API](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/IRs/Concrete-message-witness.md#L70-L117).
It derives this exact boundary from the literal message, independent output
claims, roots and allocator endpoints, then checks the real local constraints
and full padded permutation multiset. The official native Lean export is
used directly; its source SHA256 is
`c7a8af038ef29f20055958ec68a3d8ec2563b0548d6031271a18f2e913a75b55`.

## Definition 2. Before state and derived destination

The sender is address 456, nonce 1 and balance 1000, with empty code and
storage. The destination is initially absent. Each message carries value 7.
The existing [sender component](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/ZoltraakEVM/ZkEvm/Circuit/RootCreationEntry.lean#L15-L41)
authenticates current nonce 1, checks it is positive and derives old nonce 0.
It does not increment the nonce again. Actual creation-address `41/42` calls
and Keccak receipts bind the destination to the canonical RLP preimage
`d69400000000000000000000000000000000000001c880`.

The resulting address is
`0x1cf5c39a1828b446da31fadb01059f2a6b9b327b`.
It is included in the authoritative prelude warm set. The root target
component consumes its actual warm history; deleting that public member
makes the complete witness fail. Initially absent raw account fields have
balance/nonce/handle/size/existence zero and the normalized Keccak(empty)
code hash, as required by the account representation.

Canonical RLP and an independent secure HexaryTrie fix the before root:
`c3e4725d7fa16abd0908e993f1cd2552b23a0016142fc7fd93284511e5bb3ccd`.
The successful after state has sender nonce 1/balance 993 and destination
nonce 1/balance 7, empty storage and the actual one-byte STOP runtime code.
Its independently fixed root is
`d9496f94908ecfd9f3256b864218b0e1cab81d9307aa2341d243931c825afea6`.
Every failed creation has the original before root as its after root.

## Definition 3. Literal constructors and output claims

The immutable input view starts at full-64-bit byte offset 2⁴⁰+31.
Each input provider is distinct from the fresh frame and code owners.
The fixed constructors below execute actual opcode components; their known
finite sequences are selected explicitly, with no universal interpreter.

| Case | Literal initcode | Constructor behavior |
| --- | --- | --- |
| Deploy | `5f5f5360015ff3` | PUSH0, PUSH0, MSTORE8, PUSH1(1), PUSH0, RETURN |
| REVERT | `5f5f5360015ffd` | Same writes and length, ending with REVERT |
| Exceptional fault | `fe` | Actual first-byte fetch is undefined and enters shared fault |
| Deposit failure | `5f5f5360015ff3` | Actual successful RETURN has only 199 gas left for a 200-gas deposit |
| Forbidden prefix | `60ef5f5360015ff3` | Actual MSTORE8 writes EF; actual RETURN exposes it; authenticated prefix check rejects |

Deploy and REVERT each execute six opcodes and spend 15 execution gas,
including immediate memory expansion. Deploy additionally spends 200 gas
for its one-byte code deposit. The EF constructor spends 16 execution gas
before deployment rejection. There is no second memory-expansion charge.

Expected public returned bytes are one zero byte for deployment and REVERT,
and empty for exceptional/deployment failures. Root CREATE keeps its actual
runtime return view on success; the nested-CREATE rule clearing parent
RETURNDATA does not apply to this root output contract. Public output claims
fix status, remaining gas, refund zero, byte size, Keccak of these actual
bytes and zero logs before invoking the output binder.

## Definition 4. Actual creation and deployment chain

Root admission starts the message journal at zero. Real sender metadata,
address derivation, target checks and creation birth precede execution.
Birth appends four actual undo entries: target metadata, created flag,
sender balance and destination balance. The prelude sender nonce is not
one of those entries.

The existing [initcode bridge](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/ZoltraakEVM/ZkEvm/Circuit/RootCreationEntry.lean#L150-L182)
emits every matching copy, after-copy, fresh-owner and RAM-declaration
obligation. It copies immutable namespace 2 input exactly once into a fresh
RAM buffer and scans it with mode 3. The genuine scan-only completion `44`
authorizes execution. No initcode hash or manifest is claimed or computed.
The scan constructs actual immutable code, jump bitmap and properties.

Actual root frame initialization creates constructor context `92`, never
root CALL token `72`. Actual launch and the literal opcode sequence produce
raw halt `16`. The existing [constructor completion](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/ZoltraakEVM/ZkEvm/Circuit/RootCreationReturn.lean#L4-L36)
consumes `92` and this real halt, emitting result `71` directly. No unchanged
halt is replayed, no synthetic parent is supplied and no token authorizes
an unprocessed successful halt.

Deployment authenticates the first runtime RAM byte, checks size/prefix
and deducts the 200-gas deposit. Its actual snapshot request copies the
stable one-byte return into a second fresh code buffer. Existing scan/hash
components compute Keccak(00), then actual installation journals both old
code-hash and metadata fields after the four birth entries. It preserves
the current nonce/existence and installs the real new handle/size/hash.
Success retires the actual head 6 through root settlement.

REVERT/fault instead consumes the actual failed halt. Deposit and prefix
rejection consume the actual successful halt with their genuine failure
conditions. Root settlement runs four actual undo visits to mark zero,
restoring sender balance 1000, target absence and created flag zero while
retaining sender nonce 1. REVERT preserves its stable one-byte RAM view and
remaining gas; the other failures expose empty output and zero gas.

## Definition 5. Account, code and lifetime authentication

Actual paired trie traversal and the root-state gate bind both selected
addresses to the independent roots in [Definition 2](#definition-2-before-state-and-derived-destination).
The sender's balance/metadata endpoints are authenticated, with empty-code
identity. The target's balance/code-hash/metadata endpoints and all lifecycle
flags come from the real postexecution or postrollback resource histories.
No raw-final field is guessed from an intended world outcome.

Deployment has one genuine positive-size runtime manifest. The new surviving
account reads it from timestamp 0 to 1; its hash-completion declaration
promises that actual final timestamp. Initial absence requires no manifest,
and scan-only initcode supplies none. No completed code `40` is replayed or
accepted from an unrelated private job.

Both surviving accounts delegate storage work in role 0. For all failures,
the absent target delegates role 2 from the authenticated initial empty
storage root, with zero selected slots; the surviving sender remains role 0.
This is account-authorized discard, not an independent storage-delete right.

Literal `89/90/101` come from the same admitted context, including the derived
warm destination, all three auxiliary headers, complete NUMBER-2 block window
and one blob hash. They close actual input/warmth/context histories. Real
scratch/anchor/journal declarations close root RAM, both code buffers when
present, stack, cold fields, code/bitmap/properties and log-metadata demand.
Scanner promises use the actual final read timestamps, including later public
output hashing and the installed-code manifest reader. Undone journal cells
remain declared at their true final stamps. No private result or lifetime
record remains at the public boundary.

## Definition 6. Measured complete-message costs

These include setup, copies/scans, real constructor visits and pure helper
calls, deployment/rollback, account roots, public output, auxiliary facts and
all resource declarations. Keccak permutations are counted separately from
Boolean rows. These are finite executions, not general worst-case budgets.

| Case | Status | Gas in → out | Visits | Boolean rows | Boolean terms | Keccak-F |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| Deployment | 0 | 10000 → 9785 | 211 | 129498 | 825998 | 10 |
| Constructor REVERT | 1 | 10000 → 9985 | 124 | 62440 | 393538 | 5 |
| Constructor fault | 2 | 10000 → 0 | 110 | 48051 | 309830 | 4 |
| Insufficient deposit | 2 | 214 → 0 | 119 | 59834 | 375568 | 4 |
| Forbidden EF prefix | 2 | 10000 → 0 | 119 | 61402 | 391596 | 4 |

Together: 683 visits, 361225 Boolean rows, 2296530 terms, 21819 witness words
and 27 Keccak permutations. The typed whole-message API accepts all five.
The existing 922-component catalogue and global 52-word tuple bound are
unchanged. No implementation gap or executable source change was needed.

## Definition 7. Rejection evidence and reproduction

Seven typed claims per case reject: changed before root, after root, literal
initcode byte, public output hash, public gas, admitted value, or omission of
the actual derived warm destination. All 35 fail the maintained API's full
public/permutation boundary. These are temporary executable demonstrations,
not new source tests or a formal refinement theorem.

All artifacts use `/tmp/evm-self-root-create-`: `compose.py`, `trace.py`,
`server.rs` and its binary; five actual `*-frames.json`, `*-claim.json` and
`*-report.json`; combined `report.json`, `costs.csv`, `stage-costs.csv`,
`boundary-jobs.json` and `handoff.json` with exact hashes. Run
`/tmp/eth-verifier/bin/python /tmp/evm-self-root-create-compose.py`.
The runner compiles the official native catalogue once, and uses the
published maintained copy/hash/account/public/auxiliary/message APIs plus
actual component visits. The independent RLP/trie calculation supplies
preimages and fixed public roots; it is not a private authentication oracle.
