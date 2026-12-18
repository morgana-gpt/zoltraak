# One-hop CALL code delegation

This is an implemented direct Word DSL phase for zero explicit transfer.
It connects existing [CALL preparation and entry](Word-DSL-calls.md) through
one authenticated code designation. Original addresses are ordinary: they
exclude the selected native set 1–17 or 256. The initial four bodies cover
ordinary destinations; two additional bodies below cover warm native
destinations and delegated-access OOG. Account/code authentication, valid
initial warm-set admission, root authority and settlement remain enclosing
obligations.

## Definitions

The **original recipient** is the full 160-bit target address of CALL,
CALLCODE, DELEGATECALL or STATICCALL. Its **designation** is exactly the
23-byte code EF0100 followed by a 20-byte **destination address**. A **hop**
reads the destination's actual account metadata and selects that account's
raw code owner and complete size for execution.

The **original recipient metadata** is its nonce, code owner, packed complete
code size/existence and persistent epoch. It travels unchanged through the
hop. A **code owner** identifies the immutable bytes to execute; it does not
select the child's storage owner or epoch. Existing entry selects the
original recipient owner/epoch for CALL/STATICCALL and the parent owner/epoch
for CALLCODE/DELEGATECALL. Zero explicit transfer does not constrain inherited
DELEGATECALL CALLVALUE to zero.

The EIP specifies one hop: a designation encountered at the destination is
executed as raw code instead of being followed again. A native destination
is treated as empty code, and code-reading EXT operations retain the original
raw designation. Those native destinations are excluded from this initial
four-body leaf and handled by the warm-only outcome below.
[EIP-7702: delegation indicator](https://eips.ethereum.org/EIPS/eip-7702#delegation-indicator)

## Owned packet and first lookup

No new channel is introduced. Existing channel 31 carries the 27 Prepared
coordinates, three destination-address words and four original-recipient
metadata words. The packet is owned by the first lookup and consumed by the
destination lookup; its coordinates are expressions, not an inferred
physical-input ABI.

The [first lookup](https://github.com/morgana-gpt/zoltraak/blob/83d135615341c9341000c766aa2e41de2b07fd1e/ZoltraakEVM/ZkEvm/WordDsl/CallDelegationZero.lean#L89-L143)
has separate warm/cold bodies. It binds actual account kind-16/key-2 metadata
with complete size 23 and existence one, authenticates the actual original
warmth and namespace-7 code property, clears parent return data and pays the
original access charge. The property payload is exactly
[destination low64, destination middle64, destination high32 XOR 2³², 0].
Range32 on the complete high address word prevents any unused bits from
cancelling the literal designation flag. No independent advice flag declares
that the original code is a designation.

The literal original size 23 proves that the empty-deletion touch predicate
cannot hold, independently of balance or nonce. The phase therefore needs
no balance read and does not trust an incoming no-touch Boolean. It preserves
all original recipient metadata in the channel-31 output. Both full address
checks use exact upper-limb OR and the selected low native registry.

## Destination lookup and gas order

The [destination lookup](https://github.com/morgana-gpt/zoltraak/blob/83d135615341c9341000c766aa2e41de2b07fd1e/ZoltraakEVM/ZkEvm/WordDsl/CallDelegationZero.lean#L152-L193)
has warm/cold bodies and reads only destination account metadata and warmth.
It never reads that code owner's delegation property. The full packed
metadata carrier is decoded with the existing checked low-size slice and
Range33. Its actual code owner and size become the channel-29 execution
selection, while original recipient metadata remains unchanged. The selected
account's persistent epoch is authenticated but never substitutes for the
child's storage epoch. Selected size zero can use the existing direct
no-touch empty completion; depth 1024 uses the existing zero-result body.

The EIP adds 2600 for a cold destination and 100 when warm.
[EIP-7702: gas costs](https://eips.ethereum.org/EIPS/eip-7702#gas-costs)
Both actual access charges occur before entry computes the EIP-150 cap.
Each is an immediate packed-hot subtraction with a checked bit-32 boundary,
so it cannot borrow gas from stack height or paid memory. Insufficient gas
fails the successful source's constraints; it is not represented by an
arbitrary outgoing failure bit in this leaf.

The first lookup advances clock t to t + 1 and the second to t + 2. Each
cold body consumes the actual head and one coupled zero journal triple,
records the transaction-scoped warmth change and advances the owned frontier.
Both appends precede the child rollback mark. In self-delegation, the second
lookup must consume the first lookup's newly written metadata/warmth history.
It therefore sees warm one and pays 100. The resource permutation rejects
a second cold read, an initial timestamp reused as current, or a duplicate
initial endpoint; no special self-address conformation is needed.

## Checked implementation and geometry

| Body | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Original designation, warm | 56 | 87 |
| Original designation, cold | 62 | 102 |
| Ordinary destination, warm | 50 | 70 |
| Ordinary destination, cold | 56 | 85 |

The source adds four bodies and changes no existing source record, packet,
resource schema or chiplet. Exact JSON comparison preserves the 24 prior
sources reused by its replay. These are local layout counts; the real
preparation, code loading, entry, providers and return/copy bodies have their
own geometry. No performance claim follows from these numbers.

Ten complete WHIR proofs link actual opcode preparation, memory charging,
account/warmth and journal providers, one-hop resolution and the existing
child/empty/depth/return/parent bodies. Every case derives the original
property through real direct allocation, scanning and CodeFinalization.
One runless allocator stream connects owner 99's code allocation to child
owner 100, when a child is needed. The finalizer's exact hash request and
completion remain explicit external accelerator endpoints; no source
predicate asserts a Keccak result. The fixture supplies byte-consistent
digests, without claiming their cryptographic proof.

Coverage includes all four CALL bytes, every pair of warmth prices,
inherited-context DELEGATECALL, cached parent fault, self-delegation and
A→B→C. In the latter case B's authenticated raw code is a designation;
entry executes its EF first byte and faults instead of accessing C. Empty
destination success and depth-1024 zero are also connected. A cap-binding
case requests the full 256-bit maximum and observes actual child gas 9844
from available gas 10000 after both access charges.

Sixteen freshly constructed false proofs, 187 source guards and 72 selected
native exclusions reject. Controls remove or change the actual property
producer, forge its byte view/destination/epoch/result/gas, reuse self-history
timestamps, and attempt a second cold self lookup. Retained sources, named
inputs, drivers, reports and exact runtime hashes are at
/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-one-hop-v1.

## Warm native destination and access-gas fault

The [warm-only native outcome](https://github.com/morgana-gpt/zoltraak/blob/c14b878d1fcebb6b9b3d747a8a9827c08556ee6a/ZoltraakEVM/ZkEvm/WordDsl/CallDelegationZero.lean#L201-L240)
binds the complete upper address limbs to literal zero in channel 31 and
checks exact low membership in 1–17 or 256. It consumes an actual literal-one
warmth history, advances its timestamp and pays 100. The resolved execution
owner, size and native flag are all literal zero: this runs empty code and
does not invoke a native accelerator or read destination metadata. The
original size-23 metadata still establishes absence of a deletion touch.
Existing empty/depth bodies perform the actual outcome.

There is no cold-native success body. EIP-2929 includes every precompile in
the transaction's initial warm-address set; valid warm-set admission is an
explicit enclosing requirement here. The local source still authenticates
its real warmth history rather than assuming it from a number or fixture.
[EIP-2929: specification](https://eips.ethereum.org/EIPS/eip-2929#specification)

The [pooled OOG body](https://github.com/morgana-gpt/zoltraak/blob/c14b878d1fcebb6b9b3d747a8a9827c08556ee6a/ZoltraakEVM/ZkEvm/WordDsl/CallDelegationZero.lean#L247-L272)
reads actual canonical destination warmth and proves remaining gas is below
100 or 2600 accordingly. It advances that timestamp, preserves the payload
and emits the actual exceptional parent halt with zero gas. It authorizes
no destination metadata read, second warming append, child allocation or
success-result write. Already performed first-phase effects remain owned
for the enclosing frame rollback. This checkpoint ends at that halt and
does not claim to execute the enclosing rollback.

| Additional body | Committed primary words | Arithmetic port-image words |
| --- | ---: | ---: |
| Warm native destination to empty code | 37 | 44 |
| Pooled delegated-access OOG | 35 | 24 |

Nine additional complete WHIR proofs cover all four CALL bytes, native
addresses 1/17/256, cached parent fault, depth 1024, and ordinary warm/cold
plus native-warm OOG. Each retains the genuine first designation-property
producer. Twelve false proofs and 60 source guards reject, including a
coherent cold-native fixture, a [1,1,0] full-address masquerade, forged warmth,
lost first-phase warming and wrong gas/result. All 52 reused source records,
including the four checked one-hop bodies, remain exactly unchanged. Retained
data and runtime provenance are at
/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-delegated-outcomes-v1.
The actual replay sources are published with the
[frozen CALL replay](../benchmarks/word-chiplets/call-replay/README.md).

## Explicit remaining boundaries

Original addresses remain ordinary; destinations use the ordinary-code
phase or the warm-only native-empty outcome above. The deterministic reference examines delegation before checking
original native status, while the legacy circuit excludes original native
addresses from the property read. Compare
[reference ordering](https://github.com/morgana-gpt/zoltraak/blob/83d135615341c9341000c766aa2e41de2b07fd1e/ZoltraakEVM/ZkEvm/EVM/Frames.lean#L42-L50)
and [legacy ordering](https://github.com/morgana-gpt/zoltraak/blob/83d135615341c9341000c766aa2e41de2b07fd1e/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L67-L69).
This leaf preserves that visible scope gap; it does not silently choose the
eventual original-native semantics. Destination-native empty completion and
delegated-access OOG now have the actual additional producers above. Nonzero transfer,
authorization-list processing, account/code-root authentication, root
admission/settlement and formal Lean equivalence are not proved by these
conditional execution traces.
