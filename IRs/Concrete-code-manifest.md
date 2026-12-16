# Retained code hash and size binding

This is the immutable link between an account's code handle/size and its
authenticated code hash. It extends the
[code catalogue](Concrete-code-loading.md#definition-9-retained-code-manifest),
without adding a component ID or consuming code-loading completion (channel flag 40) twice. A component
means a fixed matrix and its ports; a visit means one instance of that
component. The manifest helpers construct expressions/ports to inline into
account components; they are not an independent read/write service.

## Definition 1. Manifest record

For a globally fresh nonzero code handle K and positive byte size S, the
manifest is the nine-word memory history

`[1, 7, K, S, timestamp, H0, H1, H2, H3]`.

The four H limbs are the EVM 256-bit word digest, low limb first. The memory key
is namespace 7, owner K, index S. The positive byte size is part of that key,
so handle, size and digest share one timestamp instead of requiring separate
size/hash histories. Namespace 7/index 0 remains exclusively the existing
delegation property; a manifest reader must require K>0 and S>0.

The meaning is: immutable raw-code namespace 5 under K contains exactly S
catalogue bytes, and their Keccak-256 is H. Globally fresh allocation and
exclusive loader ownership prohibit a second manifest declaration for K.
Different handles may declare identical code. Sharing a handle means sharing
the same declared bytes, not merely supplying two unlinked equal hashes.

## Definition 2. Source-qualified hash completion

The shared hash request remains
`[32, run, ticket, startClock, namespace, owner, address, size]`.
Cursor 33 and its source fields are unchanged. Completion 34 now appends those
source namespace/owner fields after its original four digest limbs:

`[34, run, ticket, endClock, H0, H1, H2, H3, namespace, owner]`.

Empty begin and every padded final component preserve them. The existing
clock/digest positions do not move. The two concrete clients match the
entire source identity: code loading requires namespace 5/owner K, while
KECCAK opcode resumption requires namespace 0/owner equal to its saved frame.
The Rust slice coordinator checks the same ten-word completion and closes
the actual native-receipt/source-history boundary.

Composition requires uniqueness of `(run,ticket,namespace,owner)` among
outstanding requests. Different code handles may share run/scanner clock.
One fresh catalogue reaches exactly one mode 0/1 hash request; scan-only mode 3
reaches none. The only other internal request producer is KECCAK on frame
RAM, whose ticket is its control clock. External clients that repeat a job
for the same source owner still need distinct tickets. Address and size are
not echoed in completion, so source identity does not remove that condition.

## Definition 3. Hashed declaration and physical ABI

After the actual namespace 5 hash completion, `code_load_hash_complete` sends
code-loading completion (channel flag 40) unchanged and declares the manifest inline. It sends the record
at timestamp 0 and receives the identical full record at the caller-supplied
closing timestamp. A final timestamp 0 permits exact cancellation when no
account reader needs that handle. No separate declaration visit is needed.

Its original ten physical scalars retain their positions:
run 0, clientTicket 1, handle 2, size 3, hashTicket 4, endClock 5, digest 6…9.
Input 10 is the newly appended manifest closing timestamp. The existing 65
Boolean rows and 449 terms are unchanged; witness width increases 11→12 words.
Its ports become two sends/three receives. Source-qualified 34 remains 10 words,
and code-loading completion (channel flag 40) remains its original 10-word packet.

The empty loader emits handle 0/size 0/Keccak(empty) directly and declares no
manifest. The scan-only snapshot/44 path declares none. A hashed CREATE2
initcode snapshot can have a manifest, but this does not install that handle
as account code: the account/deployment client still binds its own fields.

## Definition 4. Inline account read

A nonempty account binding draws K/S from its actual metadata and H from the
authenticated account codeHash. In the same account component it receives
`manifest(K,S,previous,H)` and sends `manifest(K,S,next,H)`, preserving all
fields. `codeManifestReadGuards` requires K>0, S>0 and previous<next using
64-bit unsigned comparison. No timestamp increment or subtraction can wrap.
The enclosing account component owns its existing control/KV/leaf ports;
the manifest creates no new control protocol or standalone component.

Multiple accounts may reuse K by serializing arbitrary strictly increasing
stamps, for example 0→20→30. Two reads cannot both consume the initial record
without leaving a full-history permutation residual. All readers and the
single declaration share the same digest and size-index key. Closing the
promised final record completes that history. Wrong hashes, sizes, handles,
previous stamps or forked reads cannot be hidden by private input advice.

## Definition 5. Empty and absent accounts

Handle 0 binds size 0 and the constant digest
`0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470`.
It has no manifest read or repeated declaration. The one-time empty
namespace 7/key 0 property anchor remains separate.

This preserves the existing
[account admission](Concrete-account-opcodes.md#account-fields): an absent
account has B=N=K=S=E=0 and stored H=Keccak(empty). Present empty code also
has K=S=0/H=Keccak(empty). Trie absence is established by E0; it does not
replace the stored hash with zero. EXTCODEHASH's external dead-account result 0
is a separate opcode rule. Balance-only account probes need not load code;
when a client authenticates nonempty K/S metadata, it must bind that pair to
the manifest and the old account hash.

## Definition 6. Implementation and execution boundary

The production change replaces nine existing component definitions: the empty
hash begin, six final components, code hash completion and opcode resumption.
No component IDs are added. Boolean row/term counts and the catalogue's
maximum 52-word tuple remain unchanged. Generic hash finalization retains its
existing alignment costs; this change adds source wiring rather than hashing
logic. The public hash report's completion becomes 10 words.

Actual temporary executions include 270 accepted cases: ten direct/snapshot/
empty/scan-only catalogue cases, two full KECCAK entry/hash/resume cases,
256 shared-hash cases (all 32 alignments at lengths 0/1/31/32/135/136/137/272),
and manifest-free present-empty/absent account bindings. Source namespaces
0/2/5, real native permutation/finalization receipts, scanner declarations, copy/RAM
declarations and repeated account reads are included. The combined actual
matrix execution closes against requests/account endpoints and outgoing
ready/control endpoints; no helper result is supplied as a trusted oracle.

Two direct code loads deliberately share run/scanner clock and use different
fresh handles. Their completions, final 40 claims, account hash endpoints and
manifest reader hints are consistently crossed. The sole remaining residual
is four source-qualified 34 records: source hashes cannot exchange owners.
Other negative boundaries cover false manifest hash/size/handle, wrong prior
stamp, forked repeated-handle reads, and requesting a manifest from scan-only
code. Local matrix guards reject handle 0, size 0/key 0, repeated/backwards stamps
and wrap. An absent stored raw-hash 0 boundary also rejects against the actual
empty-digest binding.

These are concrete execution checks, not source tests or refinement proofs.
Initial account endpoints still need the enclosing authenticated old-trie
terminal, root admission and program ownership arguments. This module supplies
the retained link for that terminal; it does not claim to implement the
complete account authentication pipeline.

Artifacts: `/tmp/evm-code-manifest-changed-workers.json` (nine replacements),
`/tmp/evm-code-manifest-changed-costs.csv`,
`/tmp/evm-code-manifest-workers.json` (all 59 affected-family definitions),
`/tmp/evm-code-manifest-report.json` and
`/tmp/evm-code-manifest-frames.json`. Temporary inline account adapters remain
outside source and outside the production factory.
