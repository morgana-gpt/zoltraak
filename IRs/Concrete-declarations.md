# Shared scratch declarations

Scratch declarations supply the initial and final endpoints of timestamped
[memory histories](Concrete-resources.md#memory-history). One family serves
RAM (namespace 0), stack (3), cold-frame fields (4) and staged log metadata (21).
Normal opcode, copy and frame components perform the accesses between those
endpoints. Declarations do not add a separate component visit to each access.

## Definition 1. Declaration demand

The owner supplies a demand on channel flag 5:

`[5, namespace, run, owner, limit, finalClock]`.

`limit` is an exclusive key bound, not a promise that every lower key is used.
`finalClock` bounds each declared history's final timestamp. The resource
allocator supplies fresh owners and unique demands; the declaration family
preserves those identities rather than creating owners itself.

## Definition 2. Scratch declaration cursor

A cursor on channel flag 107 is:

`[107, namespace, run, owner, nextKey, limit, finalClock]`.

`nextKey` is the lower bound for the next declared key. Every batch preserves
namespace, run, owner, limit and finalClock. Channel 107 belongs to this shared
zero-initialized scratch protocol, including every payload it can emit; other
components must not forge its cursors.

Immutable node declarations retain channel flag 4 and their specialized
namespace 20 components. Coupled journal declarations retain channel flag 23.
Their different initialization and grouping protocols cannot enter channel 107.

## Definition 3. Shared anchor

`declare_scratch_anchor` consumes one [declaration demand](#definition-1-declaration-demand)
and the stream's final [cursor](#definition-2-scratch-declaration-cursor), and
emits a cursor with nextKey = 0. It checks that namespace is exactly one of
0, 3, 4 and 21, including the namespace carrier's high bits.

Namespace membership is checked once at the anchor. Strict cursor progress in
all registered batches excludes disconnected cursor cycles, so every balanced
scratch declaration stream must connect to such an anchor. The separate cursor
channel prevents a zero-initialized batch from borrowing an immutable node's
anchor or bypassing its namespace check.

## Definition 4. Declaration batch

The three registered batch bodies are `declare_scratch_16`, `declare_scratch_8`
and `declare_scratch_1`.
For keys k₁,…,kₙ and an incoming cursor c they check
c ≤ k₁ < … < kₙ < limit, and each final timestamp ≤ finalClock.
The outgoing cursor is kₙ + 1. Since kₙ < limit ≤ 2⁶⁴−1, this increment cannot
wrap. Strict comparison between consecutive keys avoids constructing each
previous key plus one; direct comparison against limit avoids limit minus one.

For each key, a batch sends the memory record with timestamp 0 and value 0,
and receives the caller's final timestamp and value. The global permutation
relation connects these records to the actual intervening accesses. Keys can
be sparse, but cannot repeat within or across batches.

## Implementation layout

The [Lean constructors](../ZoltraakEVM/ZkEvm/Circuit/Declarations.lean) share one
namespace input. Their six scalar header words are, in order:
run, owner, nextKey, limit, finalClock, namespace. A batch appends one key,
one final timestamp and four final-value limbs per declared word. The anchor
uses only the six header words. The checked namespace is projected onto five
bits and then zero-extended in every port descriptor. This retains the full
64-bit caller input and its high-bit exclusion while avoiding 59 unnecessary
variable coefficients per namespace occurrence. Labels and tuple word counts do not
change.

The main registry includes these four definitions once. CALL, CREATE and LOG
reuse them through their existing demands instead of registering their own
namespace-specific families. The old `call-cold` exporter selection is retained
as an alias for `scratch-declarations`; both export the shared four bodies.

## Measured cost and batching

The previous scratch families registered 36 IDs: one anchor and batch sizes
1 through 8 for each of four namespaces. The current shared family has four
IDs. The per-body measurements below are produced by the concrete compiler;
witness words are physical packed frames and matrix terms include constants.

| Component | Boolean rows | Matrix terms | Witness words |
|---|---:|---:|---:|
| `declare_scratch_anchor` | 78 | 130 | 7 |
| `declare_scratch_1` | 257 | 1,535 | 16 |
| `declare_scratch_8` | 1,622 | 10,971 | 79 |
| `declare_scratch_16` | 3,182 | 21,755 | 151 |

These definitions together contain 5,139 rows and 34,391 terms, compared with
45,344 rows and 321,648 terms in the four original families. The shared
anchor adds a one-time 78-row namespace check per declared resource.

The initial plan used only 16/1 batches: three IDs, 3,517 rows and 23,420
terms. Measurements of short resources justified adding one eight-key tail
body. It costs one additional ID and 10,971 static terms, while replacing
eight singleton visits saves 434 rows, 1,309 terms, 98 tuple words and seven
visits. Full sixteen-key batches keep their original efficiency. Sizes two
and four are not registered.

For N = 16q + 8e + r, where e is 0 or 1 and 0 ≤ r < 8, the coordinator greedily
uses q sixteen-key visits, e eight-key visits, r singletons and one anchor.
A singleton transfers 32 tuple words, an eight-key visit 158, a sixteen-key
visit 302 and the anchor 20, counting sends and receives before padding.
The total is 18N + 14(q + e + r) + 20 words. The
[optimization backlog](Concrete-optimization-backlog.md#opt-003-shared-scratch-declarations-and-fewer-batch-sizes)
records this measured refinement of the initial plan.

The initial 16/1 policy used 3,933 rows and 500 words for fifteen keys, versus
4,394 rows and 318 words with the old eight-key/seven-key visits. For a cost
rows + λ·portWords it improved that tail only for λ < 461/182 ≈ 2.533.
The selected 16/8/1 policy uses 3,499 rows and 402 words: its crossover against
the old policy is λ < 895/84 ≈ 10.655. For sixteen keys it still uses 3,260
rows and 322 words, versus the old 4,654 and 336. Remaining singleton tails
still have a transport tradeoff; catalogue area alone does not settle it.

Seven maintained CALL/CREATE witness assemblies contain 42 scratch resources,
mostly shorter than sixteen keys. Replaying their actual old batch sizes gives
the following visit-weighted comparison. These are integration samples, not a
production workload estimate.

| Cost across those resources | Previous 1–8 | Initial 16/1 | Selected 16/8/1 | Selected minus previous |
|---|---:|---:|---:|---:|
| Boolean rows | 41,093 | 34,373 | 32,637 | −8,456 |
| Matrix terms | 284,480 | 191,195 | 185,959 | −98,521 |
| Tuple words transferred | 3,564 | 4,712 | 4,320 | +756 |
| Declaration visits | 81 | 163 | 135 | +54 |

The initial 16/1 execution-cost crossover was λ ≈ 5.854 rows per tuple word,
or 81.259 terms per word. With the eight-key tail it is 11.185 rows per word,
or 130.319 terms per word. These execution costs are distinct from the static
catalogue savings above. Further batching decisions require the backend
transport coefficient and representative transaction traces.

## Executable witness interface

The [Rust coordinator](../src/programs/evm/declarations.rs) accepts
`scratch-declarations JOB.json` through the component tool. A job supplies
`run`, `namespace`, `owner`, `limit`, `final_clock` and `words`. Each word has
`index`, `timestamp` and four low-first 64-bit `value` limbs describing its
claimed final history.

The coordinator sorts the supplied keys, executes the actual 16/8/1 kernels and
anchor, validates their local equations, and checks exact permutation balance
against the demand plus initial-zero/final-history endpoints. It returns actual
frames for composition. The caller composes them with the demand producer and
memory-access frames to authenticate those final endpoints in the transaction.
