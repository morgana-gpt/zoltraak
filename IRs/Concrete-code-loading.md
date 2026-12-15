# Immutable code loading and JUMPDEST construction

## Definition 1. Code catalogue

A **code catalogue** is the collection of immutable resource histories used by
execution and account resolution. A nonzero **code handle** identifies one byte
sequence of declared length N and its two derived resources:

| Namespace | Key | Value |
| --- | --- | --- |
| Raw code 5 | Word index i | Bytes 32i through 32i+31, in EVM big-endian byte order. |
| JUMPDEST bitmap 1 | Word index i | Low bit j is one exactly when byte 32i+j is an executable JUMPDEST; the upper 224 bits are zero. |
| Code property 7 | Zero | An EIP-7702 delegation designation, encoded by [Definition 4](#definition-4-delegation-property). |

The [concrete workers](../ZoltraakEVM/ZkEvm/Circuit/CodeLoading.lean) construct
these resources through Boolean circuits and inline memory-history ports.
This is resource-level code preparation below EVM opcode execution: it does
not execute an opcode, charge EVM gas, authenticate an account trie, or decide
whether contract creation succeeds. The EVM caller supplies those decisions
and consumes the [ready record](#definition-7-code-ready-record).

Each 256-bit value uses four 64-bit limbs, low limb first. Byte zero of a raw
word is consequently bits 248–255 of that value. The bitmap's bit order is
deliberately different: the earliest byte has the least significant bitmap
bit. The [existing JUMP workers](../ZoltraakEVM/ZkEvm/Circuit/Jump.lean)
consume this bitmap directly.

## Definition 2. Code-loading request and fresh handle

A **code-loading request** is the eight-word control record

`[36,run,clientTicket,clock,N,sourceKind,sourceRAMOwner,sourceByteAddress]`.

For N>0 there are two source kinds:

* Kind 0 supplies raw word preimages as private inputs to the scanner. Both
  source fields in the request are literal zero. The computed digest must be
  compared against the authenticated account code hash by the caller.
* Kind 1 snapshots N bytes of RAM namespace 0, starting at sourceByteAddress,
  before scanning. The caller must bind this request to the intended CREATE
  or CREATE2 input slice. This path checks N≤49152, checks the source address
  and its nonempty endpoint strictly below 2²⁶, and rejects source/target
  owner aliasing.

Both nonempty paths consume the global allocator `[27,nextOwner]` inline,
use nextOwner as the code handle, and emit `[27,nextOwner+1]`. Zero and allocator
overflow are rejected. The global allocator invariant supplies freshness
across runs and across every other resource allocation. A memory-history key
does not include run, so restarting the allocator per run would be incorrect.

For N=0, source kind 0 or 1 instead emits handle zero, length zero and the
known Keccak-256 digest of the empty sequence. The source fields are ignored.
This path allocates nothing and performs no copy, scan or hash request.

There is one additional kind-2 root authorization:

`[36,0,0,finalPropertyTimestamp,0,2,0,0]`.

It declares the zero-valued property at namespace 7, handle zero, key zero.
The root supplies this authorization exactly once globally, rather than once
per empty-code job. Empty raw code and its bitmap contain no words. A property
that is never read can use finalPropertyTimestamp=0 and cancel its initial and
final records directly.

## Definition 3. Scanner cursor and PUSH countdown

A **scanner cursor** is the ten-word control record

`[37,run,clientTicket,clock,handle,N,index,remaining,pushSkip,snapshot]`.

It denotes the next aligned 32-byte code word. The owned cursor starts with
index=0, remaining=N and pushSkip=0. Each word visit consumes
count=min(remaining,32) live bytes, increments index and clock once, and
subtracts count from remaining. The snapshot field is a fixed Boolean selecting
whether this visit must also read the aligned snapshot RAM word.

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

There are first-word and subsequent-word conformations for each source kind,
not 32 scanner alignment conformations. The first-word conformation binds
index=pushSkip=0 and remaining=N. Subsequent visits require a nonzero 59-bit
word index and a checked six-bit countdown at most 32. The initialized cursor
and its exact successor establish remaining=N−min(32·index,N); no independent
arbitrary cursor may be injected into this owned control family. An exhausted
cursor may have index=2⁵⁹ after a maximal 64-bit length, because it performs no
further indexed access.

## Definition 4. Delegation property

A **delegation designation** is exactly 23 bytes: 0xef0100 followed by a 20-byte
address. On the first word only, the worker checks N=23 and this prefix.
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

Trailing bytes of the final raw word are unrestricted on the direct-input
path. The scanner suppresses their bitmap bits, the property uses the exact
length and prefix, and the hash consumes exactly N bytes. No 256-bit padding
mask is constructed for each word. The snapshot path obtains its final padding
from the fresh, initially-zero target RAM.

## Definition 6. RAM snapshot and hash continuation

A **RAM snapshot** uses the [shared copy engine](Concrete-copy.md), targeting
RAM namespace 0 at address zero under the fresh code handle. The loader emits
its existing declaration demand

`[5,0,run,handle,ceil(N/32),2⁶⁴−1]`,

the forward-copy cursor

`[17,run,copyTicket,clock+1,0,sourceRAMOwner,sourceByteAddress,handle,0,N,N,0]`,

and a private saved continuation `[39,run,clientTicket,handle,N,copyTicket]`,
where copyTicket is the incoming clock. The join consumes the matching copy
completion `[6,run,copyTicket,endClock]`, requires endClock>copyTicket, and starts
the scanner at endClock. It does not allocate another handle. Each scanner
visit then reads the aligned target RAM word inline, checks its previous
timestamp is below the scanner clock, and preserves its value at that clock.
Source alignment is handled once by the existing copy engine.

A **hash continuation** starts only after remaining becomes zero. It saves

`[38,run,clientTicket,handle,N,hashTicket]`

and emits the generic Keccak request

`[32,run,hashTicket,hashTicket,5,handle,0,N]`.

Here hashTicket is the scanner's current clock; the original clientTicket is
retained separately. Completion is

`[34,run,hashTicket,endClock,digest0,digest1,digest2,digest3]`.

The join binds the run and hash ticket and requires endClock>hashTicket. The
generic service reads the declared raw-code history and uses distinguished
native Keccak permutation/finalization components. The loader contains no
Boolean Keccak permutation or abstract whole-code authentication predicate.

The current execution domain is serial: the global clock advances between
jobs and other hash clients, so no two outstanding hash requests share the
same (run,hashTicket). The driver must preserve this invariant; fresh code
handles alone do not establish ticket uniqueness. A future parallel caller
can allocate unique tickets separately without changing the hash-service ABI.

The loader owns its private cursor and continuation families 37–39 and its
declared catalogue keys. Requests 36 and ready records 40 are its client
interface; requests 32 and completions 34 are the shared hash-service interface.
Composition must reserve all payloads these families can emit, including
guessed output tickets, rather than reserving only installed component IDs.
The allocator and copy interfaces are shared through their specified linear
protocols. No second implementation may forge a loader continuation or a
catalogue declaration under the same handle.

## Definition 7. Code-ready record

A **code-ready record** is

`[40,run,clientTicket,endClock,handle,N,digest0,digest1,digest2,digest3]`.

It binds the completed catalogue construction to the original request and to
the generic hash result. It does not by itself authenticate that byte sequence
as an existing account's code. Existing-account entry must compare the digest
against the authenticated account code hash before installing the handle.
Creation must bind the snapshot request to the intended initcode slice and
separately apply its CREATE/CREATE2 address and deployment rules. These caller
obligations also determine when code loading occurs and how it is charged.

## Components and measured cost

There are eleven component IDs. Measurements use the generated Boolean
matrices; source words are four 64-bit witness limbs. The largest loader tuple
has twelve words, below the catalogue-wide 52-word bound.

| Component | Boolean rows | Purpose |
| --- | ---: | --- |
| `code_empty_anchor` | 0 | Once-only empty property declaration. |
| `code_load_empty` | 63 | Zero-length completion. |
| `code_load_direct` | 192 | Fresh handle and direct scan start. |
| `code_load_snapshot` | 593 | Fresh handle, checked copy range, RAM declaration and copy start. |
| `code_load_after_copy` | 65 | Join copy completion. |
| `code_scan_direct_first` | 1721 | First word, bitmap and delegation property. |
| `code_scan_direct_rest` | 1681 | Subsequent word and bitmap. |
| `code_scan_snapshot_first` | 1786 | First word plus snapshot RAM read. |
| `code_scan_snapshot_rest` | 1746 | Subsequent word plus snapshot RAM read. |
| `code_scan_done` | 0 | Start generic hash. |
| `code_load_hash_complete` | 65 | Join hash completion and emit ready. |

For N>0 put W=ceil(N/32). Exactly W scanner visits construct the catalogue.
The snapshot path additionally writes W target words through the existing copy
engine. Copy planning, fragment costs, RAM declarations and generic hash
components are separate shared costs. There is no per-byte service dispatch,
no runtime JUMPDEST validation loop, and no duplicated alignment family for
the scanner. Enough 64-bit clock space must remain for the complete job.

## Refinement statement and current validation

The refinement statement to prove is: under fresh allocation, exclusive
declaration/control ownership, serial unique tickets and closed memory-history
boundaries, every complete accepted loading trace produces exactly the source
byte sequence, its PUSH-aware JUMPDEST bitmap, the property in
[Definition 4](#definition-4-delegation-property), and its Keccak-256 digest.
Conversely, every admitted source sequence with sufficient clock space has
such a trace. This statement is conditional on the native cryptographic
component contract; binding the digest to authenticated state is the caller's
separate obligation. Lean refinement and ownership proofs remain deferred.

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
