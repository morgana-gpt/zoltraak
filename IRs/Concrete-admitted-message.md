# Authoritative admitted-message inputs

An **admitted message** is the literal execution context supplied after
transaction validation, nonce/authorization changes and initial warmth
preparation, but before the message's value/creation/touch effects. This
page defines how one such context supplies the concrete public packets.
The [message entry](Concrete-root-admission.md) and
[public state/output gates](Concrete-design.md#definition-7-roadmap-and-completion-criteria)
remain actual components of the resulting proof.

## Definition 1. Expected context and authority

`admitted_message::AdmittedMessage` contains:

- Run, fresh generation, positive initial clock and CALL/CREATE kind.
- Canonical caller/target addresses, a 256-bit word value and gas below 2³².
- One immutable input owner, a full 64-bit byte offset and the exact bytes.
- Block/environment fields, an authoritative block-hash map and blob array.
- The complete post-prelude warm-account and warm-slot sets.

An address has three low-first limbs and a 32-bit top limb. A 256-bit word has
four low-first 64-bit limbs. CREATE's target is literal 0: actual address
derivation belongs to its existing hash-backed entry, and initcode is at
most 49152 bytes. Empty input may have an arbitrary 64-bit offset. Nonempty
input requires offset+length<2⁶⁴.

The caller/verifier constructs this context from its expected literal data.
It does not accept a context reconstructed from private execution hints or
an untrusted prover report. `normalize` prepares deterministic public input
packets; it is not a transaction validator or a cryptographic opening oracle.

The transaction prelude, real block-history values and correctness of the
post-prelude warm sets are upstream admission contracts. Normalization does
not infer these facts from private state. In particular it does not silently
add or remove a warm address. Valid transaction access-list processing must
already have produced mathematical sets before they are encoded as lists.

## Definition 2. Message and environment authorizations

`normalize` derives the existing [message authorization (channel flag 89)](Concrete-root-admission.md#definition-2-message-authorization-channel-flag-89)
from this context. Input length is the actual byte-array length. CALL uses
the supplied canonical target; CREATE requires target 0. The full post-intrinsic
gas budget is retained, without a CALL opcode fee,63/64 split or stipend.

The same function derives [environment authorization (channel flag 90)](Concrete-root-admission.md#definition-5-environment-authorization-channel-flag-90).
ORIGIN is the zero-extended caller address. COINBASE is a canonical address.
BLOBCOUNT is the length of this context's actual blob array. Remaining fields
follow `rootEnvironmentKeys` order. NUMBER used by history expansion is that
same 90 value; no independent private limit is accepted.

The normalizer rejects noncanonical addresses, zero initial clock, gas≥2³²,
invalid CREATE target/size, wrapping nonempty input geometry and duplicate
warm members or block-map indices.

## Definition 3. Auxiliary public facts (channel flag 101)

A **public fact** is an authoritative incoming 101 packet. Its second word
is a subtype, so trailing-zero permutation padding cannot identify a header
with an address 0 member.

| Subtype | Layout | Meaning |
|---:|---|---|
| 0 | `[101, 0, namespace, run, generation]` | One header for each namespace 12/13/14 declaration stream |
| 1 | `[101, 1, namespace, run, generation, owner[3], key[4]]` | Initially warm slot 13 or account 14; account key is literal 0 |
| 2 | `[101, 2, run, inputOwner, index, value[4]]` | One exact immutable namespace 2 word |
| 3 | `[101, 3, namespace, run, index4, value[4]]` | One exact readonly block 18 or blob 19 history word |

All supplied warm members appear once. Their order in the public multiset
has no semantic effect; the normalizer emits stable numeric address/key
order. Transient storage has no public nonzero members: its stream starts
every declared key at 0.

Input facts cover exactly the 32-byte words intersecting the authorized
slice. Bytes occupy EVM big-endian word positions; bytes outside the view
in its first/last word are canonical 0. Word indices have 59 bits even when
the byte offset is near 2⁶⁴. Packing is linear in actual input bytes, rather
than allocating a buffer whose length is the offset.

For NUMBER=N, block-history facts cover N−i for 1≤i≤min(N,256). Every
missing map entry produces an authoritative literal 0. Blob facts cover
indices 0…count−1 with values from the same array that determines 90's count.
Invalid BLOCKHASH/BLOBHASH queries already cancel their unused history
pairs in the opcode components and need no extra facts.

Known input/history values are fixed by these public packets. Their later
declarations are affine wiring, without byte copying, hash recomputation,
private membership advice or a per-read service.

## Definition 4. Ownership and composition

Each nonempty immutable input provider owns its namespace 2 words once.
Sharing a view across messages requires one genuine declaration provider
for the shared map, rather than two competing declarations. Fresh
generations similarly separate transient/warm histories between messages.

`normalize_batch` supplies a simple profile with distinct runs, distinct
generations and distinct nonempty input owners. It rejects repeated owners
rather than manufacturing another provider. A caller composing individually
normalized messages must retain these ownership conditions or explicitly
provide the shared declaration once.

`NormalizedMessage::input_boundary` is 89,90 and all 101 facts. It contains no
raw history records, private declaration cursor, root trie work (channel flag 81) or guessed
execution result. The enclosing proof additionally supplies its genuine
allocator and fixed [public root claim](Concrete-root-state.md).
The execution/declaration composition must consume every authoritative fact
and leave no raw 2/12/13/14/18/19 or environment 6 endpoint open. Public output
uses independently fixed [summary/event claims](Concrete-root-public.md).

If a different statement exposes only commitments to bytes or context, its
actual hash/opening clients must bind those commitments to the values used
here. These literal facts are not a substitute for that work. Such clients
may reuse the existing resource hashing components, with genuine receipts
and declaration closure; a host lookup alone does not establish the link.

## Definition 5. Maintained interface and refinement targets

Run `evm-components normalize-message MESSAGE.json`. This path prepares
public packets without loading or compiling a circuit catalogue.
The Rust API is `admitted_message::{normalize,normalize_json,normalize_batch}`.
`NormalizedMessage` exposes `authorization`, `environment`, `auxiliary`,
`input_boundary` and `report_json`.

The refinement target is that normalization of a valid context produces
exactly its message/environment authorizations, three unique stream headers,
all and only its warm-member facts, exact intersecting input words, and the
complete valid block/blob history domain with the specified values. No
private witness may vary a known initial value while preserving those
public packets and closing the owned declaration histories. General proof
integration remains deferred until implementation/cost review.

The implementation is
[admitted_message.rs](../src/programs/evm/admitted_message.rs).
Independent concrete reference executions cover 53 valid cases and 14 rejected
cases: byte alignments and maximum offsets, maximal CREATE initcode, numeric
warm-set order, all-ones keys, NUMBER windows including 2²⁵⁶−1, blob count
coupling, duplicate public facts and malformed address/gas/view bounds.
Evidence is `/tmp/evm-admitted-message-normalization-report.json`.
No proof or source-test file is added.
