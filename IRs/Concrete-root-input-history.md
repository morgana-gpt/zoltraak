# Literal root input and block/blob histories

## Definition 1. Authoritative admitted context

These three components close readonly histories from literal PUBLIC/owned
admitted-message data. The SAME context supplies authorization89,
environment90 and facts101. In particular inputSize equals the byte-array
length, ORIGIN is the admitted caller, and the BLOBHASH count comes from the
actual blob array. The [transient/warmth family](Concrete-root-transient-warmth.md)
handles the other three auxiliary namespaces.

This is explicit literal normalization. A private packet generator with a
claimed digest does not open a public input/environment commitment. If the
final public interface contains commitments instead of literal bytes/maps,
an actual hash/opening client must bind these same resource values to them.
That is an additional obligation; literal-context validation does not
silently narrow the general root-acceptance goal.

A component is a matrix plus resource ports, and a visit is one instance.
There is no input copy, added hash or standalone read service in this family.
Existing opcode/hash/copy accesses retain their inline readonly histories.

## Definition 2. Immutable input packing

The admitted input is a view(owner,offset,L,B), with |B|=L. Owner globally
identifies one genuine immutable declaration provider. Shared views may
reuse a provider only with one identical underlying map and linear read
histories; two providers may not redeclare the same owner/index differently.

Offset/length are full64-bit values. For L>0, offset+L<2⁶⁴; an empty view
has no input words and may have an arbitrary offset. Each intersecting word
index i=floor((offset+j)/32),0≤j<L, has59 bits. Its EVM big-endian value is
Vᵢ=Σ B[j]·2^(8·(31−((offset+j) mod32))) over those j with that index. Bytes
outside the authorized view are deterministically zero, including first/
last word padding. Numeric V uses four low-first64-bit limb carriers.

The public norm emits exactly one row per such word:

`[101,2,run,inputOwner,index59,value4]`.

These known indices/values are derived from89 and B, never selected from
execution hints. For a nonempty high-offset view, index may be2⁵⁹−1;
there is no26-bit or child-RAM narrowing. Namespace2 contains its actual
short memory record `[1,2,owner,index,timestamp,value4]`.

## Definition 3. Block and blob context

Let N be the admitted NUMBER word. The public block rows cover the ENTIRE
valid window k=N−i for1≤i≤min(N,256). Their value is the same environment
map's getD(k,0). Thus a missing valid map entry has an authoritative literal0
row; a witness cannot substitute an arbitrary history value or invent a
private default. NUMBER is representable as the full256-bit field used by
the opcode, with no local64-bit index truncation.

The blob rows cover exactly indices0…|blobs|−1 and their array values.
Environment90's count at key49 is derived from that same array. The public
rows for either history are

`[101,3,namespace,run,index4,value4]`, namespace18 or19.

Actual history records use the fifteen-word KV shape, owner(0,0,0),
generation=run, full256-bit key and value. The transaction generation used
for storage/warmth is not substituted for this execution-scoped generation.

Existing BLOCKHASH verifies1≤NUMBER−index≤256 by full-width arithmetic.
BLOBHASH verifies index<count. Invalid queries return0 and cancel the
unused history pair, so no declaration for an invalid index is needed.
Valid queries must consume the true declared history. A zero result from
an in-window missing map entry uses its genuine public0 row.

## Definition 4. Declaration components and exact physical ABI

| Component | Physical inputs |
| --- | --- |
| `root_input_declare` | `[run,inputOwner,index59,word4,finalTS]` =8 |
| `root_block_history_declare` | `[run,index4,value4,finalTS]` =10 |
| `root_blob_history_declare` | `[run,index4,value4,finalTS]` =10 |

Each consumes its authoritative101 row, sends the initial timestamp0
resource record, and receives the identical value at its actual final
stamp. Unused known public rows close at timestamp0 while still consuming
their public fact. Input index is canonical59-bit at both public/memory
ports; high private hint bits cannot alter it. History keys remain full256.

Uniqueness and valid geometry come from the public-norm constructor, whose
keys are fixed by the one admitted context. There is no private map lookup,
search/sort or variable byte shifter here. All three components have zero
Boolean rows/terms; values and fixed fields are affine wiring. Their
longest resource record is15 words, below the library's52-word native limit.
They advance no clock and charge no gas.

## Definition 5. Lifetime and acceptance obligations

Final stamps may include later readonly input accesses by the public output
binder, beyond message settlement. They must match actual histories, not a
premature root-clock bound. Input values stay stable throughout execution,
copy/hash clients and public-output processing. Empty results do not require
invented source words. There is no overwrite/free operation for these maps.

The intended unproved refinement is: given the genuine literal context and
exclusive declaration providers, complete permutation matching makes every
valid input/history read equal that context's value. All authoritative rows
must be consumed and no raw namespace2/18/19 endpoint may remain at complete
root acceptance. Environment90 must likewise close its genuine namespace6
histories. Persistent roots, input commitments and public output/log claims
remain separate linked obligations. No source tests or baseline Boolean
proofs are added.

## Definition 6. Export and executable boundary evidence

`ExportRootAuxiliary.lean` exports exactly the eight transient/warmth
components and these three literal components as JSON on stdout. The
factories are `rootTransientWarmthWorkers` and `rootInputHistoryWorkers`.
Build the module with `lake build ZkEvm.Circuit.RootInputHistory`, then run
`lake env lean --run ExportRootAuxiliary.lean`. This focused export neither
registers shared library components nor changes maintained cost tables.

The [executable evidence](Concrete-root-transient-warmth.md#definition-8-executable-evidence-and-limits)
closes actual high-offset input and history queries, including valid
BLOCKHASH whose absent map entry must be0, and invalid indices that need no
active history record. Substituting a private input/history word or index
leaves an actual public101 permutation mismatch. Environment90 and all101
packets match the maintained normalizer on each complete fixture.
