# Authenticated zero-padded execution code

## Definition 1. Semantic code and execution view

The **semantic code** C is the byte sequence of length N bound by a
[code catalogue](Concrete-code-loading.md#definition-1-code-catalogue).
For a positive, globally fresh code handle, the **execution view** E has
E[i]=C[i] for 0≤i<N and E[i]=0 for N≤i≤N+32. Namespace 5 stores E in
complete big-endian 32-byte words. Put N=32q+r with 0≤r<32: its physical
word indices are 0 through q+1, inclusive.

The scanner masks bytes after N in the final original word at its declaration
ports. It preserves the whole source RAM word on snapshot paths; execution
padding does not assert authenticity of discarded source bytes. The scanner's
PUSH countdown and bitmap still process only the first N bytes. The existing
scan-completion component declares the added zero words inline: q+1 always,
and q only when r=0. For r>0 the q declaration ports form an exact 0→0
cancelling pair because the scanner already declared the partial word.

No component ID, private control family, resource lookup or declaration visit
is added. The final timestamps of the two possible padding words are private
closing promises, filled from their actual complete readonly histories.
An unread padding word can close at timestamp zero. Computing q and q+1 uses
59/60-bit word indices; it does not compute the potentially overflowing
64-bit byte expression N+32.

Handle zero is the **empty-code exception**. Empty root entry, child entry
and empty constructor entry produce STOP or an immediate halt without an
active namespace-5 read. They declare no execution words under handle zero.
This avoids restarting a shared, run-independent history on every message.
The existing once-only empty delegation-property declaration is unchanged.

## Definition 2. Valid execution control

An owned execution-control record with nonterminal dispatch identifies an
actual instruction within C. Its PC points immediately after that opcode.
An ordinary sequential successor lies at PC≤N; a PUSH1…PUSH32 successor lies
at PC+k≤N+32. A successor selected from the zero tail is STOP, which halts
without fetching another opcode. Initial nonempty dispatch reads C[0].
Taken jumps require destination<N and a set JUMPDEST bitmap bit; zero-condition
JUMPI instead performs the ordinary sequential fetch.

This invariant is established by code preparation and entry and preserved by
opcode transitions. It is a composition obligation, not a local permission to
inject arbitrary execution-control packets. In particular an attacker cannot
supply an unbounded private PC and claim the corresponding padding exists.

## Definition 3. Successor fetch and truncated PUSH

Every performed sequential fetch directly extracts the byte from its
authenticated execution word. It requires previousTimestamp<clock and advances
that history to clock. It has no PC<N comparator, EOF byte mask or
EOF-dependent timestamp selection. A source failure still cancels its code
read; completed undefined original successor bytes still select shared fault
65536. Fixed code ports remain present.

PUSH reads at most two neighboring execution words, selected only by alignment.
The result is the next k bytes as a big-endian integer; authenticated zero
padding supplies missing bytes of truncated immediates. The one-word
conformation accepts an immediate and successor inside one physical word,
including a successor in that word's padding. The general conformation needs
no variable mask based on semantic bytes remaining. PUSH32 at the final
original byte can read N…N+31 and fetch STOP at N+32, which is why a single
appended zero byte would be insufficient.

## Definition 4. Unchanged semantic consumers

CODESIZE, CODECOPY and EXTCODECOPY bounds, account code metadata, deployment
limits and deposit gas, code manifests, Keccak requests and CREATE2 address
derivation retain N and the first N original bytes. Padding is excluded from
every code hash and initcode hash. The JUMPDEST bitmap has entries only for
original words and ignores trailing bytes; padding never becomes a jump
destination. Cached CALL/CREATE continuations retain the actual fetched byte
or the shared fault tag and do not refetch a guessed conformation.

## Concrete ABI and ownership

Scanner physical inputs are unchanged: direct 16 words, snapshot 17 words.
`code_scan_done` appends final timestamps for words q and q+1 at inputs 9 and
10, growing from 9 to 11 words. `code_scan_only_done` appends them at inputs
8 and 9, growing from 8 to 10 words. Their cursor and ready/hash packets are
unchanged. All opcode argument layouts, control helper arguments, catalogue
handles and semantic size fields are unchanged.

The loader owns fresh positive handles and their complete code/bitmap/property
histories. Its exhausted cursor authorizes each padding declaration exactly
once. Matching the readonly histories authenticates zero padding at actual
fetches. A false word or closing timestamp must fail the complete permutation
boundary even if an isolated private witness passes local arithmetic checks.
There is no new read/write service component.

The Lean refinement and ownership statements remain unproved. Executable
matrix and complete-history evidence checks the finite implementation and its
interfaces; it does not replace those statements or extend the admitted-message
boundary to transaction validation.

## Isolated measured cost

This comparison holds the compiler and control transport fixed at the
pre-packing baseline. It measures the padding/fetch change separately from
hot-context packing. The component-ID count and visit count are unchanged.

| Component | Before rows | After rows | Witness-word change |
| --- | ---: | ---: | ---: |
| Normal ADD | 1,175 | 1,038 | −2 |
| Normal JUMPDEST | 770 | 633 | −2 |
| One-word PUSH family | 2,723 | 2,521 | −4 |
| Generic PUSH family | 6,528 | 5,701 | −13 |
| Pessimistic PUSH family | 7,019 | 6,263 | −12 |
| Normal JUMPI | 1,472 | 1,409 | −1 |
| Scanner first/rest, direct | 1,721 / 1,681 | 1,977 / 1,937 | +4 |
| Scanner first/rest, snapshot | 1,786 / 1,746 | 2,042 / 2,002 | +4 |
| Existing scan completion | 0 | 126 | +4 |

A code word's one-time preparation adds 256 Boolean rows and 1,024 terms;
one completed catalogue adds 126 rows and 498 terms. A typical successful
sequential opcode saves 137 rows, 916 terms and two witness words. Thus a
catalogue used only once for a short path can cost more to prepare; the saving
comes from repeated opcode visits, without repeated EOF logic. PUSH also
removes its semantic truncation mask. Fixed code ports remain present.
Across the catalogue the isolated change removes 19,221 rows, 127,821 terms
and 292 physical witness words, including all new preparation costs. Two
additional send/receive pairs exist only on each existing scan-done body.
The whole-message cost must include actual scanner, hash and opcode visit
multiplicities; a catalogue-wide static sum alone is not an execution estimate.

## Executable boundary evidence

The focused compiled executions cover 45 complete loader/fetch history cases:
all 32 PUSH32 tail alignments, partial words with deliberately nonzero private
source padding, nonzero truncated PUSH immediates, aligned and partial EOF ADD,
zero-condition JUMPI at EOF, unchanged semantic CODESIZE, completed-next-byte
faults, source-failure cancellation, unaligned hashed/scan-only snapshots, and
all three empty loading modes. Bitmap values and original-length Keccak digests
are checked against independent byte constructions. All actual source, copied
RAM, execution, bitmap, property and continuation boundaries close. Five
mutations reject stale EOF timestamps, nonzero execution padding and attempted
jumps into partial/aligned padding. These cutpoint cases assume the valid
incoming execution control in [Definition 2](#definition-2-valid-execution-control).

The same component slice also passes five complete admitted root CREATE
messages: runtime deployment, REVERT, exceptional fault, insufficient code
deposit gas and forbidden 0xef runtime prefix. A complete ordinary storage
message still authenticates its code manifest, changes a persistent slot and
closes paired account roots. The maintained typed message-witness API accepts
all six exact public boundaries. Their 968 actual visits contain 39 native
Keccak permutations; source code hashes, runtime size/deposit and output claims
are unchanged.

Four additional declaration-closed root CALL/CREATE empty-entry traces and
four actual empty-child CALL components have no ROM read. Arbitrary unused ROM
hints leave the child-component ports unchanged. These checks establish the
empty-entry interface behavior at their stated boundaries; they do not claim
additional complete world-state authentication for those isolated cases.

The final run uses the packed nine-word execution-control compiler as well as
padding. It preserves all 922 physical IDs and measures 1,038,458 Boolean rows,
6,403,409 terms and 45,143 witness words in the catalogue, compared with the
unoptimized baseline's 1,069,202 rows, 6,548,339 terms and 45,755 words. Normal
ADD is 954 rows and generic PUSH is 5,618 rows in this combined configuration.
The isolated padding comparison above remains separate so packing savings are
not attributed to code preparation. No proof source or source test suite was
added; refinement, transaction-prelude authentication and commitment-opening
obligations retain their existing scope.
