# Immutable input initialization and finalization

## Level and input words

This is a direct word-DSL provider for namespace 2, the immutable byte
images used by calldata clients. It supplies resource-history endpoints;
ordinary reads remain inline in their clients. Code ROM, jump-destination
bitmaps and loader properties have separate namespaces and providers.

A physical input cell holds 32 bytes in big-endian order. Its value is an
EVM word represented by four little-endian 64-bit limbs. A byte image has
an owner, a starting byte address and an exact byte length. Physical cells
overlapping that image contain the corresponding bytes, with zeros outside
its byte interval. A logical view can reference this same canonical image
without declaring a second owner or duplicating its cells.

## Exact admitted facts and byte-view metadata

The public fact for one physical cell is
`[101, 2, run, input_owner, index, limb0, limb1, limb2, limb3]`.
The four limbs must be derived from actual admitted bytes. A caller-chosen
owner or hash is insufficient to establish this fact. The experimental
boundary supplies these facts directly; transaction/block admission and
cryptographic authentication must eventually produce them.

Padded word facts do not determine the exact byte length. For example,
the images `[1, 2, 0]` and `[1, 2, 0, 0]` have identical padded cells.
The separate canonical descriptor is
`[input_owner, byte_base, byte_length, 2]`. Admission must bind that exact
descriptor into the client's cold context, independently of the word
facts. The connected validation below binds both public objects.

## Declaration demand and sorted cursor

The demand is `[110, run, input_owner, word_limit, final_clock]`.
For a nonempty image, word limit is the ceiling of
`(byte_base + byte_length) / 32`. An empty image has word limit zero and
no cell facts. Final clock is an authorized upper bound on every final
readonly history timestamp.

The cursor is
`[109, run, input_owner, next_key, word_limit, final_clock]`.
The anchor consumes the demand and final cursor, checks word limit ≤ 2^59,
and emits an initial cursor with next key zero. A batch declares one or
sixteen physical cells. Its first key is at least the incoming cursor;
later keys strictly increase. Every key is below word limit and below
2^59. The outgoing cursor is the last key plus one, without overflow.
Thus only the sparse set of touched cells needs declaration.

Each row consumes its exact admitted fact and the final history
`[1, 2, input_owner, index, final_time, limb0, limb1, limb2, limb3]`.
It emits the corresponding initial history at timestamp zero, using the
same four limb expressions, and checks final time ≤ final clock. The row
does not accept a separate initial value or silently authenticate a
promised final value.

## Ownership and readonly assumptions

History tuples omit the run identifier. Namespace-2 owners therefore must
be fresh across all canonical input images in the combined proof,
including images belonging to different runs. The admission helper checks
this globally when all images are passed in one invocation. Independently
normalizing subsets is insufficient to establish global freshness.

Matching equal initial and final values does not establish that arbitrary
intermediate clients are readonly. This provider is composed only with
valid readonly namespace-2 clients. Those clients must preserve the data
while advancing strict history timestamps. Neither owner freshness nor
readonly behavior is inferred from endpoint values alone.

## Public normalization API

`src/dsl/word/immutable_input.rs` exposes `from_images`. Each
`PublicInputImage` contains a run, owner, byte base, actual byte slice and
sparse requested physical keys. The helper returns exact public resource
facts/demands and canonical `PublicInputView` descriptors.

It rejects duplicate owners across runs, duplicate requested keys, keys
outside the image's overlapping physical cells, keys outside the 59-bit
domain, and byte endpoints that overflow u64. It handles empty data,
nonaligned bases and very large bases without allocating a leading zero
prefix. Cell rounding uses u128 so adding 31 cannot overflow a valid u64
endpoint. Work and output size depend on the requested keys, not on the
numerical byte base.

## Three source bodies and layouts

The production catalogue is `ImmutableInputDeclarations.components`:
an anchor, batch one and batch sixteen. A batch of n cells has five context
inputs, six inputs and three checked differences per cell, and one next
cursor. It therefore has 6 + 9n primary words. These are actual u64
carriers; no hypothetical one-bit physical allocation is included.

| Source | Primary words | Arithmetic image words | Resource tuples | Linked live image words |
| --- | ---: | ---: | ---: | ---: |
| Anchor | 6 | 5 | 3 | 11 |
| Batch one | 15 | 23 | 5 | 33 |
| Batch sixteen | 150 | 293 | 50 | 393 |

Linked image counts include two compressed permutation words per resource
tuple. The accompanying CSV records the compiled family counts. These
static sizes are not a timing or speedup claim.

## Connected validation

The source family passed Lean checking and export. The exact normalizer
passed 203 accepted cases and 15 rejected endpoint, key or freshness
cases, including all byte alignments, empty images and bases near 2^64.
Repeated owners were rejected both within one run and across runs. A
separate control confirms that trailing-zero length changes preserve
padded facts while changing the canonical descriptor.

One complete 94,544-byte WHIR proof connects the providers to ten real
CALLDATALOAD cases and 25 opcode visits, followed by STOP. It covers all
four word-alignment conformations, empty/out-of-bounds reads, nonaligned
images, very large bases and a sixteen-load pointer chain. The chain
touches seventeen physical cells and exercises both declaration batch
sizes. No namespace-2 history endpoint or declaration cursor remains
external. Control, stack, code and cold-context boundaries remain explicit.

Two fresh forged-state proof controls reject a coherent replacement of
the private input bytes and a trailing-zero length change, respectively.
The former is rejected by the exact public cell facts; the latter is
rejected separately by the public descriptor binding. The anchor also
rejects word limit 2^59 + 1 while accepting 2^59. This is executable
protocol validation with the current direct sources, not a formal Lean
equivalence theorem or full-transaction authentication claim.
