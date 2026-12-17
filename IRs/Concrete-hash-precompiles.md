# SHA-256 and RIPEMD-160 child drivers

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Native child invocation

A **native child invocation** is the native-control packet produced by
[CALL launch](Concrete-calls.md):

`[30, run, child, clock, address, 0, 0, gas, 0, 0, 0]`.

This module handles address 2 (SHA-256) and address 3 (RIPEMD-160). The
[concrete components](../ZoltraakEVM/ZkEvm/Circuit/NativeHashPrecompiles.lean)
authenticate the child's input descriptor, charge gas, stream actual input
bytes through pure compression components, write a stable 32-byte result to
child RAM and emit the ordinary frame-halt protocol. They contain finite
Boolean matrices and inline history ports, not a whole-input hash predicate.

The authenticated cold field `0x100` is
`[sourceOwner, sourceByteAddress, byteLength, 0]`: a view of suspended-parent RAM
in namespace 0. CALL launch binds this descriptor to the input slice and
CALLDATASIZE, creates a fresh child distinct from its source owner and keeps
the parent suspended until return. The driver rechecks the affordable 26-bit
nonempty geometry at admission. Empty input ignores the address and starts
its cursor at address 0. The descriptor's previous timestamp is below clock;
the driver preserves its value and advances its timestamp to clock.

This is a child-call entry contract. It is not a root-native adapter. The
[root-adapter gap](#definition-9-root-adapter-and-proof-boundaries) is explicit.

## Definition 2. Price and out-of-gas result

For byte length L let w=ceil(L/32). The **precompile price** is

* SHA-256: 60+12w.
* RIPEMD-160: 600+120w.

The child gas has 32 bits and L has 26 bits. The complete word count and price
are kept before subtraction: count 22 and price 29 bits suffice for this
admitted domain. Constant shifts/addition/subtraction implement the price;
there is no bigint multiplication or deferred memory allowance.

A successful entry requires gas≥price and retains gas−price throughout
compression. An **out-of-gas result** requires the opposite inequality and
emits `[16, run, child, clock+1, 2, 0, 0, 0, 0]`. Its actual descriptor read binds the
length used for that decision. It reads no source RAM, writes no output RAM
and emits no hashing cursor. Gas failure cannot be manufactured with an
unread private input length.

Hashing itself does not update accounts, lifecycle flags or a journal. In
particular, address 3's sticky-touch behavior belongs to the existing CALL
account/entry protocol and is not duplicated by this driver.

## Definition 3. Hash cursor and phases

A **hash cursor** is the sixteen-word channel flag 66 record

`[66, run, child, clock, kind, gasAfter, space, sourceOwner, address, remaining, bitLength, phase, state0, state1, state2, state3]`.

Kind 2 selects SHA-256 and kind 3 RIPEMD-160. Child entry supplies space 0 and
bitLength=8L. The source metadata, bit length and remaining gas are carried
exactly. Phase 0 requests full blocks or the first final tail, phase 1 requests
a second padding block, and phase 2 permits output retirement.

The entry initializes the standard chaining state. SHA packs h₀ through h₇
into four carriers h₂ᵢ+2³²h₂ᵢ₊₁. RIPEMD packs h₀ through h₄ into three
carriers, with h₄ in the low half of the third and its upper half zero; its
fourth cursor carrier is literal zero. Neither algorithm uses a private
starting digest in place of its initialization vector.

In phase 0, remaining≥64 requests a full block, advances the address by 64 and
decreases remaining by 64. A shorter remaining prefix requests its padded
tail and records phase 2 when remaining<56, otherwise phase 1. Phase 1 requests
the second padding block and records phase 2. An exact multiple of 64 therefore
still gets a distinct padding block after its full input blocks.

## Definition 4. Shared block request and reply

A **block request** is

`[67, run, child, ticket, clock, space, sourceOwner, address, count, firstPad, includeLength, littleLength, bitLength]`.

A **block reply** is

`[68, run, child, ticket, endClock, block0, block1, block2, block3, block4, block5, block6, block7]`.

The eight block carriers hold consecutive groups of eight bytes in
little-endian byte order. This transport format is shared by both algorithms.
The loader reads ordinary EVM big-endian RAM/immutable words and converts the
byte order by fixed wiring. SHA's compression wrapper subsequently reads
each four-byte numeric word big-endian; RIPEMD reads it little-endian.

The reusable loader admits namespaces 0,2 and 5 and retains a full 64-bit byte
address. It checks nonempty endpoints below 2⁶⁴. It has no 26-bit source bound.
Thirty-two fixed full-block conformations provide one alignment per address
modulo 32, shared by both algorithms. Alignment 0 reads two words; the other
alignments read three. These are actual memory-history pairs with unchanged
values and advancing timestamps, not per-byte service calls or copied
temporary input buffers.

The ticket is the hash cursor's starting block clock. The matching saved
compression continuation uses that same ticket; the reply must have
endClock>ticket. Every loader advances the clock once. A child has one owned
outstanding block request, and successive block clocks strictly increase.
The complete (run,child,ticket) identifies the request, including when several
independent child jobs are batched in one PermCS witness.

## Definition 5. Padding and bit length

The **first final tail** has count<64, contains exactly count source bytes,
then byte 0x80 and zeros. If count<56, its last eight bytes encode the original
bitLength. If count≥56, those length bytes occupy a separate zero-source
padding block. The second block adds no second 0x80 byte.

SHA encodes bitLength big-endian; RIPEMD encodes it little-endian. The bit
length belongs to the entire input, not to the remaining tail. Both empty
input and a full-block input receive real padding and an actual compression
call, rather than a claimed final digest.

The general first-tail matrix has a bounded variable-alignment window over three
source words. Only words intersecting the live input prefix advance their
timestamps; inactive pairs cancel exactly. Bytes after count are masked even
when their supplied source words contain nonzero padding garbage. Source
words beyond the live prefix are not required. The second-padding matrix
has no source-resource ports. A separate first-empty-padding conformation
handles count 0, including every exact multiple of 64, without that window or
any source ports. It emits byte 0x80 at position 0 plus the original encoded
length, using the same request/reply protocol.

## Definition 6. Compression continuation

A **compression continuation** uses channel flag 69 with the same fifteen payload
fields as the hash cursor. Its clock field is the block ticket; its address,
remaining and phase fields already describe what follows that block. It
retains the preceding chaining state until the matching reply arrives.

Separate SHA and RIPEMD wrappers join flags 69/68 and issue ordinary pure calls
with fixed callee IDs and arities:

| Callee | Arguments | Results |
| --- | --- | --- |
| `sha256_compress` | Four paired chaining words, eight paired numeric message words. | Four paired chaining words. |
| `ripemd160_compress` | Three chaining carriers, eight paired numeric message words. | Three chaining carriers. |

The [RIPEMD compression contract](https://github.com/morgana-gpt/zoltraak/blob/eb1c89f7e15a6255458d4ad41a8d5095e3eed5c0/IRs/Concrete-ripemd160-compression.md#L9-L41)
checks its fifth state word's unused high half. The driver also keeps the
fourth RIPEMD cursor carrier canonical zero. Actual callee receipts bind all
message words, prior state and next state. Correctness is not established by
checking a wrapper's local equations while omitting its compression visit.

Each wrapper emits the next channel flag 66 cursor at endClock, with the actual
compression result. Pure calls perform no resource access and no additional
resource-clock increment. This is the narrow pure-call interface inside the
larger concrete PermCS resource protocol.

## Definition 7. Stable output and frame halt

A **successful output** serializes the final SHA words in big-endian order,
or the five RIPEMD words in little-endian order with twelve zero prefix bytes.
Both outputs are exactly 32 bytes.

The finish component consumes phase 2, the exact initially-zero child-RAM word 0
at timestamp 0, and writes the serialized output at the cursor clock. It then
emits `[16, run, child, clock+1, 0, gasAfter, child, 0, 32]`. This RAM belongs to the
fresh native child. CALL launch and its existing scratch declaration promise
must supply and close that word; the successful child's final RAM bound must
include at least one word. Failure needs no output word and may close a zero
extent instead. No additional fresh-owner token or declaration service is
allocated by the hash driver.

The result is stable after the parent resumes: returning the borrowed parent
input as a digest view would not have that property. The shared CALL-return
consumer can now copy min(32,requestedOutputSize) bytes and resume its parent
through the ordinary halt interface. CALL's frame suspension and source-value
preservation remain the input-lifetime obligation.

## Definition 8. Components, cost and execution size

The factory `nativeHashPrecompileWorkers` exports 46 new IDs:

| Class | IDs | Boolean rows per visit |
| --- | ---: | ---: |
| SHA begin / out of gas | 2 | 547 / 277. |
| RIPEMD begin / out of gas | 2 | 509 / 239. |
| Full / tail / second-padding request | 3 | 116 / 118 / 0. |
| Shared full-block alignments | 32 | 507 aligned; 572 unaligned. |
| First final tail | 1 | 4984. |
| Zero-source first empty padding | 1 | 96. |
| Zero-source second padding | 1 | 96. |
| SHA / RIPEMD compression join | 2 | 65 each, plus the actual pure callee. |
| SHA / RIPEMD output | 2 | 128 each. |

The 46 finite driver matrices sum to 25,607 Boolean rows, excluding compression,
existing declarations and other Rust builtins. The shared
[SHA compression family](Concrete-sha256-compression.md) has 4,096 static rows
and 47,328 terms across three IDs, and executes 23,296 rows per block. RIPEMD
[compression family](Concrete-ripemd160-compression.md) retains 23,904 rows
and 226,282 terms across six IDs; its largest matrix has 5,120 rows. The largest
new tuple is the 18-word SHA pure receipt, below the existing 52-word library
bound. The changing global builtin count does not change these driver totals.

The variable-alignment first-tail matrix is an explicit efficiency-review
item. Its 4,984 rows include the bounded funnel window, live-byte mask and
padding. It is paid once for an input whose final tail is nonempty, rather
than for each full block. The dedicated empty-padding conformation saves 4,888
rows for empty input and every exact multiple of 64. Aligned nonempty tails
remain a possible later specialization.

For B=floor(L/64)+1+[L mod 64≥56], successful hashing performs B actual
compressions. Including dispatch, loading, compression wrapper and pure
callee, it needs 4B+2 visits before external RAM declarations. Starting at
clock c, output is written at c+B+1 and halt uses c+B+2. An out-of-gas child
uses one driver visit and halts at c+1. These bounds exclude CALL launch,
parent return/copy and declaration closure.

## Definition 9. Root-adapter and proof boundaries

Flags 66–69 reserve the complete cursor/request/reply/continuation alphabets,
including all payloads a conformation can emit. Compression call ownership
covers the complete actual call argument/result alphabet. Distinct tuple
lengths do not separate channels after zero padding. The driver uses none of
the raw Keccak64/65 or BLAKE2F channel flag 70 channel and adds no runtime permission
primitive. Resource histories and fresh-child ownership must be closed by
the surrounding program.

[Root SHA/RIPEMD admission](Concrete-root-hash-precompiles.md) now supplies four
separate immutable-input entry matrices, with exact full-length gas
classification and no child-only 26-bit restriction. The same 64-bit shared
loader and compression/output protocols implement both domains. The
[root-result adapter](Concrete-root-native.md) carries the final RAM view to
root finalization. Root account/input authentication, EVM root admission,
resource initialization and finalization remain separate.

The refinement statement to prove is: under the native-child producer
contract, owned channels, valid compression implementations and closed input
and output histories, accepted complete traces emit exactly the correct
SHA-256/left-padded RIPEMD-160 result and gas, or the prescribed out-of-gas
halt, preserving input bytes and all unrelated resources. Both directions,
composition into CALL and root execution remain unproved Lean obligations.
No baseline Boolean-circuit refinement theorem is claimed here.

Actual generated kernels, compression receipts and declarations closed for
both algorithms at lengths 55/56/63/64 and offsets 0/31 (sixteen complete jobs).
Separate complete jobs covered empty input with a huge ignored offset,
`abc` spending exactly its available gas,129-byte input at offset 7, and
insufficient gas with no input RAM access. Padding bytes, original bit length,
final digests, timestamps and remaining gas matched independent hashes.
A standalone full-block loader trace also closed at immutable namespace 2,
address 2⁴⁰+31. It checks the reusable loader's address width; complete root
invocations are covered by [root admission](Concrete-root-hash-precompiles.md).
These are concrete witness/matrix executions, not authentication or refinement
proofs.

Four additional complete SHA/RIPEMD jobs, each algorithm with empty input and
64-byte input, used the dedicated first-empty-padding matrix and closed their
actual compression/declaration boundaries. The 64-byte cases used an unaligned
source and retained bitLength 512 in the padding block. The original 45
definitions are retained; the new conformation is appended to the factory.

## Executable witness coordinator

The [native hash coordinator](../src/programs/evm/hash_precompiles.rs) drives
both child and root SHA/RIPEMD jobs through these actual matrices. It follows
the emitted block requests, chooses the matching alignment/padding loader and
runs the named pure compression kernel once per block. When the wrapper calls
that exact target with the same arguments, the coordinator reuses those real
witness frames and their call receipt. Target, arguments and return arity are
checked before reuse. No compression result is supplied by a trusted oracle.

The coordinator validates all local frames, matches source reads to the current
history, preserves source values and closes the complete permutation equation
against the native request/halt and touched initial/final memory records.
The tool exposes `hash-precompile JOB.json`. Its job fields match the BLAKE2F
job and add `address`, which is 2 or 3. Namespace 0 selects child admission;
namespace 2 selects root admission. The report returns the 32-byte output,
halt, visit counts and initial/final touched memory; the Rust API also returns
the full witness frames. Root-result transport is a subsequent owned join.

Actual coordinator executions cover 104 complete child/root jobs across both
algorithms, thirteen input lengths and aligned/unaligned source addresses.
They match independent digests, the exact gas/clock/visit bounds, and the
empty-padding conformation. Full 64-bit out-of-gas lengths require no source
reads. The canonical gas port also removes 64 rows from each child entry:
discarded private high bits cannot change the gas bound to native control.
