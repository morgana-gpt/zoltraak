# Immutable code loading and JUMPDEST construction

## Definition 1. Code catalogue

A **code catalogue** is the collection of immutable resource histories used by
execution and account resolution. A nonzero **code handle** identifies one
semantic byte sequence of declared length N, its padded execution view, and
two derived resources:

| Namespace | Key | Value |
| --- | --- | --- |
| Execution code 5 | Word index i | Original bytes followed by authenticated zeros through N+32, in EVM big-endian byte order. |
| JUMPDEST bitmap 1 | Word index i | Low bit j is one exactly when byte 32i+j is an executable JUMPDEST; the upper 224 bits are zero. |
| Code property 7 | Zero | An EIP-7702 delegation designation, encoded by [Definition 4](#definition-4-delegation-property). |

The [concrete components](../ZoltraakEVM/ZkEvm/Circuit/CodeLoading.lean) construct
these resources through Boolean circuits and inline memory-history ports.
This is resource-level code preparation below EVM opcode execution: it does
not execute an opcode, charge EVM gas, authenticate an account trie, or decide
whether contract creation succeeds. The EVM caller supplies those decisions
and consumes the [ready record](#definition-7-code-ready-record).

The [execution-padding invariant](Concrete-execution-padding.md) defines the physical extent and its empty-code exception. Semantic code length and all code hashes still use N.

Each 256-bit value uses four 64-bit limbs, low limb first. Byte zero of a raw
word is consequently bits 248–255 of that value. The bitmap's bit order is
deliberately different: the earliest byte has the least significant bitmap
bit. The [existing JUMP components](../ZoltraakEVM/ZkEvm/Circuit/Jump.lean)
consume this bitmap directly.

## Definition 2. Code-loading request and fresh handle

A **code-loading request** is the eight-word control record

`[36, run, clientTicket, clock, N, sourceKind, sourceRAMOwner, sourceByteAddress]`.

For N>0 there are three source kinds:

* Kind 0 supplies raw word preimages as private inputs to the scanner. Both
  source fields in the request are literal zero. The computed digest must be
  compared against the authenticated account code hash by the caller.
* Kind 1 snapshots N bytes of RAM namespace 0, starting at sourceByteAddress,
  before scanning and hashing. CREATE2 uses this path to obtain its initcode
  digest. This path checks N≤49152, checks the source address
  and its nonempty endpoint strictly below 2²⁶, and rejects source/target
  owner aliasing.
* Kind 3 copies and scans the same RAM slice under the same bounds as kind 1,
  then returns the catalogue without computing or claiming a digest. CREATE
  uses this path because its address depends on the creator and nonce,
  rather than the initcode hash. The caller must bind either snapshot kind
  to the intended initcode slice.

All nonempty paths consume the global allocator `[27, nextOwner]` inline,
use nextOwner as the code handle, and emit `[27, nextOwner+1]`. Zero and allocator
overflow are rejected. The global allocator invariant supplies freshness
across runs and across every other resource allocation. A memory-history key
does not include run, so restarting the allocator per run would be incorrect.

For N=0, source kind 0 or 1 instead emits handle zero, length zero and the
known Keccak-256 digest of the empty sequence. The source fields are ignored.
This path allocates nothing and performs no copy, scan or hash request.
For N=0, kind 3 emits the separate six-word scan-ready record with handle
zero and length zero. It also preserves clock, allocates nothing and performs
no copy, scan or hash request. It contains no digest field.

There is one additional kind 2 root authorization:

`[36, 0, 0, finalPropertyTimestamp, 0, 2, 0, 0]`.

It declares the zero-valued property at namespace 7, handle zero, key zero.
The root supplies this authorization exactly once globally, rather than once
per empty-code job. Empty raw code and its bitmap contain no words. A property
that is never read can use finalPropertyTimestamp=0 and cancel its initial and
final records directly.

## Definition 3. Scanner cursor and PUSH countdown

A **scanner cursor** is the ten-word control record

`[37, run, clientTicket, clock, handle, N, index, remaining, pushSkip, mode]`.

It denotes the next aligned 32-byte code word. The owned cursor starts with
index=0, remaining=N and pushSkip=0. Each word visit consumes
count=min(remaining,32) live bytes, increments index and clock once, and
subtracts count from remaining. Mode 0 is direct input, mode 1 a hashed RAM
snapshot and mode 3 a scan-only RAM snapshot. Mode 2 has no scanner transition.
Modes 1 and 3 both read the aligned snapshot RAM word. Their first/rest
scanner IDs are shared; mode remains unchanged in each successor cursor.

The **PUSH countdown** pushSkip is the number of following bytes still belonging
to the immediate data of an earlier PUSH1 through PUSH32 instruction. It is
between 0 and 32. Bytes within a word are processed in increasing byte order:

* A live byte with a positive countdown decrements the countdown and sets no
  JUMPDEST bit.
* A live byte with countdown zero sets its bit exactly when it is 0x5b. If it
  is in 0x60 through 0x7f, it sets the countdown to byte−0x5f.
* A padding byte beyond length N leaves the countdown unchanged and sets no
  bit, regardless of its supplied value.

PUSH0 has no immediate bytes. A truncated PUSH may finish the complete scan
with a positive countdown. A 0x5b byte inside PUSH data or beyond N never
becomes a jump destination. Invalid opcode bytes do not stop this construction.

There are first-word and subsequent-word conformations for direct input and
RAM snapshots, not separate scanner IDs for the two snapshot modes or 32
scanner alignment conformations. The first-word conformation binds
index=pushSkip=0 and remaining=N. Subsequent visits require a nonzero 59-bit
word index and a checked six-bit countdown at most 32. The initialized cursor
and its exact successor establish remaining=N−min(32·index,N); no independent
arbitrary cursor may be injected into this owned control family. An exhausted
cursor may have index=2⁵⁹ after a maximal 64-bit length, because it performs no
further indexed access.

## Definition 4. Delegation property

A **delegation designation** is exactly 23 bytes: 0xef0100 followed by a 20-byte
address. On the first word only, the component checks N=23 and this prefix.
If they hold, the property is the address in bits 0–159 and a presence bit in
bit 160, with all higher bits zero. Otherwise the whole property is zero.
For the big-endian raw word, the address is bits 72–231. An all-zero target
still has its presence bit set and is distinct from an absent designation.

## Definition 5. Immutable declarations

An **immutable declaration** sends a namespace-qualified memory record at
timestamp zero and receives the same value at its supplied final timestamp.
Every scanner visit declares one raw-code word and one computed bitmap word;
the first visit also declares the computed property. Later read visits advance
the timestamp and preserve the value, closing at the promised final timestamp.
These final timestamps are witnesses for the complete resource history and
can be filled after its consumers have been scheduled.

Fresh handles and the increasing scanner index provide distinct declaration
keys without a separate sorting loop. Composition must prevent a second
declarer from owning any of these keys. Code, bitmap and property histories
remain live for the whole program and are never deallocated.

Private trailing bytes of the final source word are unrestricted on the direct-input
path, but the scanner declares them as literal zero in the execution view.
Snapshot source RAM retains its complete actual word while the execution
declaration performs the same canonicalization. The bitmap ignores bytes
after N, the property uses the exact length and prefix, and the hash consumes
exactly N bytes. For N=32q+r the existing completion component additionally
declares word q+1 as zero and, when r=0, word q as zero. This covers every
execution byte through N+32 without adding a declaration component or visit.
Final tail timestamps are promises for actual readonly history closure; a
partial original word q is not declared twice.

## Definition 6. RAM snapshot and completion

A **RAM snapshot** uses the [shared copy engine](Concrete-copy.md), targeting
RAM namespace 0 at address zero under the fresh code handle. The loader emits
its existing declaration demand

`[5, 0, run, handle, ceil(N/32), 2⁶⁴−1]`,

the forward-copy cursor

`[17, run, copyTicket, clock+1, 0, sourceRAMOwner, sourceByteAddress, handle, 0, N, N, 0]`,

and a private saved continuation `[39, run, clientTicket, handle, N, copyTicket, mode]`,
where copyTicket is the incoming clock. The join consumes the matching copy
completion `[6, run, copyTicket, endClock]`, requires endClock>copyTicket, and starts
the scanner at endClock, preserving mode 1 or 3. It does not allocate another
handle. Each scanner visit then reads the aligned target RAM word inline, checks its previous
timestamp is below the scanner clock, and preserves its value at that clock.
Source alignment is handled once by the existing copy engine.

A **hash continuation** starts only after remaining becomes zero in mode 0
or 1. `code_scan_done` receives only those canonical modes; mode 2 and mode 3
cannot match its cursor port. It saves

`[38, run, clientTicket, handle, N, hashTicket]`

and emits the generic Keccak request

`[32, run, hashTicket, hashTicket, 5, handle, 0, N]`.

Here hashTicket is the scanner's current clock; the original clientTicket is
retained separately. Completion is

`[34, run, hashTicket, endClock, digest0, digest1, digest2, digest3, 5, handle]`.

The join binds run, hash ticket, source namespace 5 and source owner equal to
the same code handle; it requires endClock>hashTicket. Thus independent direct
jobs with the same run/clock cannot exchange hash results. The
generic service reads the declared raw-code history and uses distinguished
native Keccak permutation/finalization components. The loader contains no
Boolean Keccak permutation or abstract whole-code authentication predicate.

For mode 3, `code_scan_only_done` consumes the exhausted scanner cursor and
emits the [scan-ready record](#definition-7-code-ready-record) directly at the
scanner clock. This path emits no hash request 32, hash completion 34 or
continuation 38, and invokes neither the finalizer nor Keccak-f. Its copied
raw code, bitmap and property have the same declarations and semantics as
the hashed snapshot. A nonempty scan-only catalogue has no claimed digest,
including no placeholder zero or empty-sequence digest.

The shared service requires unique (run,hashTicket,sourceNamespace,sourceOwner)
for outstanding requests. Each nonempty hashed catalogue has a globally fresh
handle and reaches exactly one `code_scan_done`; it therefore has a unique
namespace 5 source identity even if another job shares its run/scanner clock.
No other internal client emits a namespace 5 request. External clients that
reuse an existing source owner must separately allocate distinct tickets;
fresh owners do not make repeated same-owner requests distinct.

The loader owns its private cursor and continuation families 37–39 and its
declared catalogue keys. Requests 36 and ready records 40/44 are its client
interface; requests 32 and completions 34 are the shared hash-service interface.
Composition must reserve all payloads these families can emit, including
guessed output tickets, rather than reserving only installed component IDs.
The allocator and copy interfaces are shared through their specified linear
protocols. No second implementation may forge a loader continuation or a
catalogue declaration under the same handle.

## Definition 7. Code-ready record

A **hashed code-ready record** is

`[40, run, clientTicket, endClock, handle, N, digest0, digest1, digest2, digest3]`.

It binds the completed catalogue construction to the original request and to
the generic hash result. It does not by itself authenticate that byte sequence
as an existing account's code. Existing-account entry must compare the digest
against the authenticated account code hash before installing the handle.
CREATE2 consumes this hashed record and binds its digest into address
derivation. Existing-account code loading can consume this hashed record. Account
authentication can instead read the retained immutable manifest without
consuming 40 again. The old implementation supplied no retained hash/size
binding: delegation properties alone are insufficient.

A **scan-ready record** is the separate six-word tuple

`[44, run, clientTicket, endClock, handle, N]`.

It certifies the completed catalogue construction for kind 3, with no digest
claim. CREATE consumes this record to execute its initcode, using creator
and nonce for its address derivation. Both creation clients must bind the
snapshot request to the intended initcode slice and separately apply their
address and deployment rules. These caller obligations also determine when
code loading occurs and how it is charged. channel flag 44 cannot substitute for
channel flag 40 at a client that requires an authenticated hash.

## Definition 8. Private input layouts

The [scanner cursor](#definition-3-scanner-cursor-and-push-countdown) remains
ten words: its former Boolean snapshot field becomes mode 0, 1 or 3.
The [copy continuation](#definition-6-ram-snapshot-and-completion) grows from
six to seven words by appending mode.

`code_load_after_copy` takes seven scalar inputs:
(run, clientTicket, handle, N, copyTicket, endClock, mode).
The first six positions retain their earlier meaning. Both snapshot scanners
retain physical scalar positions 0–15:

| Positions | Meaning |
| --- | --- |
| 0–7 | Run, clientTicket, clock, handle, N, index, remaining, pushSkip. |
| 8–11 | Raw code word, low limb first. |
| 12–14 | Promised final timestamps of raw code, bitmap and property. |
| 15 | Previous snapshot-RAM timestamp. |
| 16, newly appended | Mode 1 or 3. |

Because the raw word is one 256-bit expression variable, physical scalar 16
is expression variable 13. The shared scanners send and receive the same
canonical mode, formed by a literal low bit 1, bit 1 of the private mode
carrier, and zeros above bit 1. Exact cursor equality therefore accepts only
mode 1 or 3; unused local carrier bits are ignored. This is wiring, without
an extra Boolean check per word. Direct scanners keep their sixteen-input
layout and literal mode 0. Canonical execution-tail masking is included in both scanner paths.

`code_scan_done` keeps the original nine scalar positions, the cursor payload
without its flag, and appends final execution-tail timestamps at positions 9
and 10. Its arity is eleven. It normalizes received mode to the low bit, so
only mode 0 or 1 matches. `code_scan_only_done` keeps its original eight
positions, appends those timestamps at positions 8 and 9, and has arity ten.
It receives literal mode 3 and remaining 0. The timestamps close zero words
q and q+1 for N=32q+r; the q input is ignored when r>0 and its ports cancel
at timestamp zero. The cursor, hash and ready packet layouts do not change.
The three start components retain the eight-input request/allocator layout.
Both empty components retain the seven-input request payload layout.
`code_load_hash_complete` retains its original ten scalars (run,clientTicket,
handle,N,hashTicket,endClock,four-limb digest) and appends manifestFinalTimestamp as
input 10. Its physical arity is now 11; code-loading completion (channel flag 40) remains unchanged.

## Components and measured cost

There are fourteen component IDs, three added for scan-only loading.
Measurements use the generated Boolean matrices; source words are four
64-bit witness limbs. The largest loader tuple
has twelve words, below the catalogue-wide 52-word bound.

| Component | Boolean rows | Purpose |
| --- | ---: | --- |
| `code_empty_anchor` | 0 | Once-only empty property declaration. |
| `code_load_empty` | 63 | Zero-length completion. |
| `code_load_scan_only_empty` | 0 | Zero-length scan-ready, without a digest. |
| `code_load_direct` | 192 | Fresh handle and direct scan start. |
| `code_load_snapshot` | 593 | Fresh handle, checked copy range, RAM declaration and copy start. |
| `code_load_scan_only_snapshot` | 593 | Same checked copy start, preserving scan-only mode. |
| `code_load_after_copy` | 65 | Join copy completion. |
| `code_scan_direct_first` | 1977 | First word, bitmap and delegation property. |
| `code_scan_direct_rest` | 1937 | Subsequent word and bitmap. |
| `code_scan_snapshot_first` | 2042 | First word plus snapshot RAM read. |
| `code_scan_snapshot_rest` | 2002 | Subsequent word plus snapshot RAM read. |
| `code_scan_done` | 126 | Declare execution tail inline and start generic hash. |
| `code_scan_only_done` | 126 | Declare execution tail inline and emit scan-ready. |
| `code_load_hash_complete` | 65 | Join source-bound hash completion, declare manifest and emit ready. |

For N>0 put W=ceil(N/32). Exactly W scanner visits construct the catalogue.
The snapshot path additionally writes W target words through the existing copy
engine. Copy planning, fragment costs, RAM declarations and generic hash
components are separate shared costs. There is no per-byte service dispatch,
no runtime JUMPDEST validation loop, and no duplicated alignment family for
the scanner. Enough 64-bit clock space must remain for the complete job.

With execution padding, each scanner adds 256 rows, 1,024 terms and four
witness words to canonicalize its execution word. The first/rest direct
scanners use 43/44 witness words; snapshot scanners use 46/47. Each completion
adds 126 rows and 498 terms, using 12 witness words for hashed mode and 11
for scan-only mode. Its two additional send/receive slots declare the tail
inside the existing visit. There are no new IDs or control packets. The
shared after-copy join and empty/start/hash-completion components are unchanged.
These isolated measurements use the original control-transport compiler;
subsequent hot-context packing is a separate optimization.

For N>0 the scan-only loader uses W+3 loader visits (start, after-copy, W
scans and done), plus shared copy/declaration visits. Its Keccak visit count
is exactly zero. Compared with hashed snapshots it omits the hash-completion
join and the entire hash-service execution. Empty scan-only requests use
one visit with no allocation or accelerator.

## Refinement statement and current validation

The refinement statement to prove is: under fresh allocation, exclusive
declaration/control ownership, unique source-qualified hash requests and closed memory-history
boundaries, every complete accepted loading trace produces exactly the source
byte sequence as the prefix of its zero-padded execution view, its PUSH-aware
JUMPDEST bitmap, the property in
[Definition 4](#definition-4-delegation-property), and the matching ready record.
For modes 0/1 the ready record also contains its Keccak-256 digest; mode 3
contains no digest and uses no hash implementation.
Conversely, every admitted source sequence with sufficient clock space has
such a trace. In hashed modes this statement is conditional on the native
cryptographic component contract; mode 3 is independent of that contract.
Binding a digest to authenticated state is the caller's
separate obligation, using the retained manifest below. Lean refinement and ownership proofs remain deferred.

Actual exported matrices were executed for empty jobs, PUSH data, cross-word
PUSH32, truncated PUSH with nonzero trailing padding, invalid opcode followed
by JUMPDEST, all-JUMPDEST words, valid and invalid designation prefixes/lengths,
and multi-block code. Unaligned RAM snapshot cases were linked through actual
copy, scanner and native hash executions. Their complete declaration and
continuation boundaries balanced exactly, and digests matched an independent
Keccak implementation. The two 273-byte paths were also rerun against the
40-component hash service and used its fixed aligned-16 final conformation.
These executions validate the concrete kernels and handshakes; they are not
claimed as refinement proofs.

Focused executions after the mode-layout change cover an empty kind 3
request, a nonempty unaligned RAM snapshot with PUSH32 data crossing a code
word, and that same snapshot through kind 1. Actual copy, scanner and RAM
declaration boundaries close in each nonempty case. The scan-only path has
no hash request/continuation or Keccak visits; the hashed path still closes
its actual native receipts and returns the independently computed digest.
Cursor-port checks also distinguish modes 0/1 from 3 and exclude mode 2.
No source test files or new proof connections accompany this change.


## Definition 9. Retained code manifest

For nonempty hashed catalogues only, `code_load_hash_complete` additionally
sends the readonly record `[1, 7, handle, N, 0, digest[4]]` and receives its identical
value at the supplied final timestamp. Namespace 7/key 0 remains delegation
properties; the positive size N itself is the manifest key. Globally fresh
nonzero handles and exclusive loader ownership permit exactly one manifest
under that handle. Handle, size and digest therefore share one history and
one closing timestamp, without two separately synchronized fields.

The [inline binding contract](Concrete-code-manifest.md) requires positive
handle/size and strictly increasing reader timestamps. Each account client
binds the manifest's handle/size to its account metadata and its digest to the
authenticated codeHash. Many accounts can reuse one handle by serializing
these readonly visits. No standalone read/write component is introduced.
code-loading completion (channel flag 40) remains linear and is consumed once by its existing client;
retaining the manifest does not duplicate that completion.

Handle 0 is canonical empty code: size 0 and Keccak(empty). It has no manifest
record or repeated declaration. The once-only empty-property anchor is
unchanged. Absent accounts also store Keccak(empty), with B=N=K=S=E=0; trie absence
is E0. The external EXTCODEHASH result 0 for a dead account is separate from
that stored hash. Scan-only CREATE initcode
produces no manifest, because it has not been hashed. Hashed CREATE2 initcode
may have a manifest, but possession alone does not install persistent code:
the account/deployment client still binds its actual metadata and codeHash.

The execution-padding follow-up is measured and validated in
[the execution-view description](Concrete-execution-padding.md#executable-boundary-evidence).
It changes only the scanner's execution-word declarations and the two completion
input arities. All existing loading clients append the actual final timestamps
of words q and q+1 when constructing their witnesses; scanner, copy, hash,
manifest, request and ready layouts remain unchanged.
