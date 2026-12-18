# Account reads followed by an undefined opcode

This is a direct word-DSL source extension for BALANCE (0x31), EXTCODESIZE
(0x3B), EXTCODEHASH (0x3F) and SELFBALANCE (0x47). It adds four source
bodies to the existing ten. Each added body implements one current opcode;
the fetched undefined byte does not get a separate body. The original ten
serialized source records are byte-identical to the preceding export.

## Completed-next-fault transition

A **completed-next-fault transition** completes the current opcode and
checks that its actual fetched successor byte is undefined in the selected
fork. It then sends control to the existing shared fault body. The account
read, gas charge, stack result and timestamp updates have happened before
that control transfer. This differs from a current-opcode source fault or
an account-access gas failure: those earlier failures do not perform the
successful account read and its cold warmth change.

The [account source constructor](https://github.com/morgana-gpt/zoltraak/blob/8682f85b8fbe5a73daa7b4eb9d733acdba35a914/ZoltraakEVM/ZkEvm/WordDsl/AccountReads.lean#L115-L213)
uses the same actual account/context histories and result computation as
the existing successful bodies. The
[continuation helper](https://github.com/morgana-gpt/zoltraak/blob/8682f85b8fbe5a73daa7b4eb9d733acdba35a914/ZoltraakEVM/ZkEvm/WordDsl/StackStep.lean#L86-L99)
advances the timestamp and fetch address, preserves the completed stack
height and paid memory extent, and clears the remaining gas before
entering shared fault. The existing public `Body`, `unary` and `push`
interfaces keep their previous meaning; only named additive helpers select
this continuation.

The successor check uses all 149 defined bytes in the fork's
[OpcodeDefined table](https://github.com/morgana-gpt/zoltraak/blob/8682f85b8fbe5a73daa7b4eb9d733acdba35a914/ZoltraakEVM/ZkEvm/WordDsl/OpcodeDefined.lean#L13-L41),
including bytes whose word-DSL source migration is unfinished. STOP, MUL,
REVERT and SELFDESTRUCT therefore cannot select this rare continuation.
The INVALID byte 0xFE can select it. EOF uses the admitted zero-padded code
word, so it fetches STOP and cannot select it either. A change to the
`code_size` carrier alone does not change the authenticated padded word;
this extension does not introduce a new per-opcode bounds check.

## Warmth and journal ownership

For the three address-taking opcodes, let `w` be the actual account-warmth
bit read from kind 14 at the current transaction scope. The source checks
w ∈ {0,1} and defines c = 1 XOR w. The actual access price is 100 when
w = 1 and 2600 when w = 0. Both cases write warmth 1 at the current opcode
timestamp. SELFBALANCE reads the current storage owner's balance, costs 5,
and has no warmth or journal obligation.

A **masked journal field** is a field multiplied by c in GF(2^64). Since
c is Boolean, this either preserves the whole field or sets it to zero.
The [masked append construction](https://github.com/morgana-gpt/zoltraak/blob/8682f85b8fbe5a73daa7b4eb9d733acdba35a914/ZoltraakEVM/ZkEvm/WordDsl/AccountReads.lean#L61-L110)
shares the masked run, head timestamp, top index, opcode timestamp, prior
triple timestamp and four undo-header limbs across its resource tuples.

When c = 1, the body consumes the actual head and the three zero journal
cells at the actual top index. It emits an updated head and one real
kind-14 undo record for the target owner and transaction scope, with zero
key and previous value. The integer guards require head timestamp ≤ opcode
timestamp, prior triple timestamp + 1 ≤ opcode timestamp, and a nonoverflowing
top increment. Thus the strict prior-time condition remains strict.

When c = 0, every coordinate of all four journal receive tuples and all
four journal send tuples is zero, including the channel, namespace, run,
index, timestamp and payload. The equal zero tuples cancel as mandatory
resource tuples. They do not require an actual head, journal row or
initializer. The integer guards compare zero with zero or add zero;
there is no accidental requirement that 0 < 0. The three raw journal
advice words can be arbitrary in this branch. They are not used as an
unmasked timestamp or resource identifier.

This costs nine field products for the shared masks and four integer
add/subtract operations in each address-taking rare body, plus the
successor-membership and continuation work. These costs are confined to
these four added bodies; this document makes no timing claim. It does not
add a component for each undefined byte or duplicate the optimistic
warm/cold bodies.

## Conditional executable evidence

The [retained fixture](https://github.com/morgana-gpt/zoltraak/blob/e2d6ac0aed11c8fc4627203e45f772852d266ad2/benchmarks/word-chiplets/account_reads_next_fault_check.rs#L61-L157)
contains nine actual client visits across all four new bodies. The three
address-taking bodies cover warm and cold cases, including existing-empty
and nonce-only accounts, and exact account-emptiness OR with equal nonzero
balance limbs. SELFBALANCE covers the storage owner and the maximum valid
push height. All paths call the real shared fault body after the completed
account operation.

One complete 93,392-byte proof accepts. AccountDeclarations closes the
actual kind-16 account and kind-14 warmth histories. JournalDeclarations
closes the actual head and four cold undo triples; no individual account,
warmth, head or triple cell endpoints are public. The warm visits use
u64::MAX for all three unused raw journal inputs and check all eight
journal tuples are entirely zero. Eighteen freshly generated false proofs
reject, including changed facts, omitted providers and corrupt masked,
result, gas and opcode-membership carriers. There are 1,039 native cases:
15 guard rejections and all 256 successor bytes for each of the four bodies.
The [proof and controls](https://github.com/morgana-gpt/zoltraak/blob/e2d6ac0aed11c8fc4627203e45f772852d266ad2/benchmarks/word-chiplets/account_reads_next_fault_check.rs#L230-L284)
use the unchanged accepted runtime; no backend rebuild was part of this
gate.

Exact admitted account/warmth facts on channel 101 and one journal
boundary authorization on channel 108 remain explicit inputs. Initial and
final control, stack, immutable-code and frame-context snapshots remain
explicit authority. The fixture does not prove transaction/frame admission,
MPT or state-root authentication, EXTCODECOPY, rollback or settlement.
Cold warmth undo records remain live at the final journal boundary; a
later actual rollback must consume them through the existing journal
protocol.

Hashes, source commits, runtime-library checks and retained artifact paths
are in [account-reads-next-fault.metadata.json](../benchmarks/word-chiplets/account-reads-next-fault.metadata.json).
The accepted runtime source is 7780152c65e3ca9e463449ac5ff0710b1a0b9e7c;
all 92 linked frozen libraries were hash-checked. The full proof and frozen
inputs are retained at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/account-reads-next-fault-v1/`.
