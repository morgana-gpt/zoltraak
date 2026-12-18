# SHA3 caller and Keccak-256 sponge proposal

This is a reviewed-boundary proposal, not an implementation or a new proof
checkpoint. It targets a real EVM SHA3 (0x20) caller, actual source histories,
Keccak-f absorption and a digest-consuming EVM continuation. The existing
Keccak adapter, callable, copy interfaces and all current source records
remain unchanged. The integration checkpoint before this proposal has 344
word-DSL sources. The [BE specialization review](Word-DSL-keccak-big-endian-review.md)
replaces the explicit-swap cost baseline below with a separately keyed
word-order interface; its source/adapter gates precede implementation.

## Existing permutation and hash messages

The existing [KeccakF instruction and callable](https://github.com/morgana-gpt/zoltraak/blob/093c3b573999b6b012abd202a893e855c42ea8e7/ZoltraakEVM/ZkEvm/WordDsl/Keccak.lean#L13-L32)
accept 25 little-endian 64-bit lanes in order x+5y and produce all 25 final
lanes. The compiler commits 25 midpoint lanes. Its
[chiplet port order](https://github.com/morgana-gpt/zoltraak/blob/093c3b573999b6b012abd202a893e855c42ea8e7/src/dsl/word.rs#L998-L1001)
is input 25, midpoint 25, output 25: 75 arithmetic image words.

Absorption bodies should inline this existing instruction. Absorbed inputs
are affine views of the previous state and normalized source lanes, rather
than another committed 25-word array. Inlining adds 50 primary words for
outputs/midpoints. A separate callable frame plus caller result advice would
add 100, as well as call receipts. The existing callable remains available;
all inline invocations still join the same distinguished Keccak family.

Preserve these existing hash interfaces, including namespace/owner binding:

- Request 32: [32, run, ticket, clock, space, owner, address, length].
- Cursor 33: [33, run, ticket, clock, space, owner, address, remaining]
  followed by 25 state lanes.
- Completion 34: [34, run, ticket, clock, digest₀, digest₁, digest₂, digest₃,
  space, owner]. Digest limbs use the ordinary little-endian EVM-word order.

The [legacy slice protocol](https://github.com/morgana-gpt/zoltraak/blob/2b3ba7cf327944e4c30af2ef0e4e5c5689c98e7a/ZoltraakEVM/ZkEvm/Circuit/KeccakSlices.lean#L30-L61)
and current code-loading hash requests have these shapes. The producer must
own a unique (run,ticket,space,owner) job identity. An arbitrary duplicate
public request is not fresh authority. The EVM caller obtains its ticket
from the uniquely owned current opcode timestamp; fresh code-owner jobs use
their already authorized code-loading chain.

## Input authority and direct absorption

Allowed sources are writable RAM 0, admitted immutable input 2 and code ROM
5. A nonempty begin checks its namespace and full address+length for
64-bit overflow, then emits a zero-state cursor. Empty begin emits the
known empty Keccak digest and reads no source. SHA3's own empty fast path
can write that digest directly without entering the hash service.

Every source read is its actual nine-word history tuple: [1, space, owner,
word index, old timestamp, four EVM limbs]. Values are preserved and actual
reads advance the timestamp with strict old-time ordering. RAM reads rely
on the caller's paid-memory range and actual declared RAM histories. Input
2 relies on exact admitted input-word facts and valid readonly clients.
Code 5 relies on actual declared code histories and its separate admission.
The sponge does not supply a new hash/root/input-authentication predicate.

SHA3 reads its current frame RAM directly. It does not first copy the input
to scratch RAM or materialize a second padded byte array. Existing clients
that need a snapshot still use the actual copy cursor/completion/resume
before issuing their hash request. No copy receipt or source-read service
component is added.

For a full 136-byte block, let a = address mod 32, q = floor(a/8), r = a mod 8.
Use four public source conformations q ∈ {0,1,2,3}, each checking
address mod 32 = 8q+r and r < 8. One shared residual-byte funnel constructs
17 contiguous 64-bit words. A source cell at relative index i is active
exactly when 32i < a+136. There are five cells except q=3,r>0, when there
are six. The sixth tuple is wholly zero for q=3,r=0, including its channel,
namespace, owner, index, time and all payload limbs. No read beyond the paid
RAM extent is required. This is a computed predicate, not an activity hint.

The block xors its 17 normalized lanes into state lanes 0 through 16 and
leaves lanes 17 through 24 unchanged before the existing KeccakF. It emits
clock+1, address+136, remaining−136 and the actual new state. The guards use
complete integer quantities and require remaining ≥ 136. Repeated physical
cells between adjacent blocks use the actual preceding update timestamp.

## Endian bridge needed by the real caller

RAM EVM words store big-endian byte order, whereas Keccak lanes enumerate
those bytes from low to high. A byte reversal is therefore needed for each
absorbed 64-bit lane and for the four squeezed digest lanes.

For b = 8,16,32 define masks m₈ = 0x00ff00ff00ff00ff,
m₁₆ = 0x0000ffff0000ffff and m₃₂ = 0x00000000ffffffff. With X the word-field
polynomial basis, set u = x AND m_b and
T_b(x) = X^b·u XOR X^(−b)·(x XOR u). The masked operands cannot overflow their
ordinary shifts, and the second is divisible by X^b. Thus these field
affine views equal the two disjoint ordinary bit shifts. Composing T₈,
T₁₆ and T₃₂ reverses all eight bytes.

This uses three AND64 results, hence three primary temporaries and nine
arithmetic image words per byte reversal. No separate shifted-result words
or byte-swap component is needed. The final affine expression feeds the
actual Keccak input. Digest limb i is byteReverse(final lane 3−i), costing
twelve primary temporaries and thirty-six image words once per digest.
This helper would be authored only together with its actual sponge clients.

## Tail buckets and exact Keccak padding

Recommend three checked public tail buckets: 1..32, 33..64 and 65..135
bytes, each with four q alignments. Their normalization widths are 4, 8
and 17 lanes respectively. A single wide tail would unnecessarily commit
17 lanes even for typical 32/64-byte EVM inputs. Bucket lower/upper bounds,
alignment and masks are all source constraints; none is supplied as a
trusted flag.

For a tail of R bytes, a source cell is active exactly when 32i < a+R.
Every inactive receive/send tuple is entirely zero. Masked payloads are
reused by normalization, so unowned advice cannot affect valid bytes.
Short and medium tails need at most two and three cells; long tails use
at most five, or six for q=3. No tail read reaches beyond the last requested
byte's physical cell. Bytes within a live cell but outside the message are
removed by the checked padding mask.

Let R = 8j+u with u < 8. Use Mask64 to obtain F = lowMask(j) and
m = lowMask(8u). The complete R is checked before decomposition. Let
f_i be bit i of F, with f_(−1)=1, and p_i = f_(i−1) XOR f_i. Then p_i marks
exactly the boundary lane. For each variable lane define t_i = p_i·m and
M_i = MAX·f_i XOR t_i. Its padded data is
(d_i AND M_i) XOR p_i XOR (X+1)·t_i.
Here 1 XOR (X+1)·m = X^(8u), so the last two terms insert exactly byte 0x01
at the boundary without a second field product. The final rate lane also
xors 0x8000000000000000. Lanes known complete from the bucket lower bound
are passed directly: four for the medium bucket and eight for the long one.
For an exact 32/64-byte tail, the next lane gets the affine boundary bit;
it needs no source word. All other rate bytes are zero.

This is Ethereum Keccak padding with suffix 0x01, not NIST SHA3's 0x06.
The [Keccak sponge description](https://keccak.team/keccak_specs_summary.html)
gives the lane xor/permutation structure and final 0x80 rule. When R=135,
0x01 and 0x80 share the last byte, producing 0x81. Exact input length 136
first absorbs one full data block, then a separate zero-data padding block.
Length 137 absorbs that block and a one-byte tail. A zero-remaining tail
body performs only the constant padding permutation, with no RAM read.
These rules prevent omitting the extra permutation on an exact rate boundary.

## Core cost ledger and source count

These are algebraic instruction counts, not compiled full layouts or timing
measurements. Core primary words include 25 old-state words, the maximum
raw source payload, normalization/padding temporaries, 50 Keccak output/
midpoint words, and, for tails, twelve digest-conversion words. They exclude
the seven cursor header words, source timestamps/index arithmetic, range/
clock checks and optional-history masking.

| Absorption core | Primary words | Arithmetic image words |
| --- | ---: | ---: |
| full 136 bytes, q=0..2 | 182 | 335 |
| full 136 bytes, q=3 maximum | 186 | 335 |
| tail 1..32 | 133 | 222 |
| tail 33..64 | 157 | 282 |
| tail 65..135, q=0..2 | 224 | 459 |
| tail 65..135, q=3 maximum | 228 | 459 |
| zero-data padding tail | 87 | 111 |

For N normalized lanes the shared funnel contributes 2N+2 primary words
and 6N+5 images: one Mask64, N+1 AND64 and N field products. Byte reversal
adds 3N/9N. Padding adds 16/46 for the short/medium buckets and 30/88 for
the long one after constant-prefix folding. The Keccak instruction itself
adds 50/75. A whole optional history cell adds up to nine cached field masks,
one activity comparison and one gated strict-time comparison; with current
scalar comparison lowering that is thirteen primary temporaries and
forty-six images, excluding its raw timestamp input. Exact full layouts
must be exported during implementation, rather than treating the core
numbers as total committed/prover costs.

Proposed source families total 24: two begins (empty/nonempty), four full
alignments, twelve nonempty tails, one zero-data padding tail, four SHA3
entry conformations (empty/within/grow/pessimistic) and one SHA3 resume.
All use the existing chiplet set. Fully byte-aligned hot specialization is
not required by this first count; adding it would be an explicit component/
frame tradeoff, not a hidden alignment explosion.

## EVM entry, suspended result and real terminal

SHA3 consumes offset and length and pushes one digest, net height −1.
Its integer price is 30 + 6·ceil(length/32), paid immediately; nonempty
memory growth uses the actual memory_expand receipt. Successful admission
checks the entire offset/length words and complete paid extent. Empty entry
charges 30, authenticates the zero length at its actual stack index and
writes the empty digest there; it reads no offset or RAM.

A nonempty entry at t authenticates both operands, writes zero over the
length slot to reserve the result at timestamp t, and emits request 32
with (run,ticket=t,clock=t+1,space=0,owner=frame,offset,length). Its proposed
new packed PendingSha3 record is [tag,run,ticket,dispatch,frame,code,pc,hot,
code_size,performed]. The tag is deliberately unassigned pending ownership
review. Existing legacy channel 35 is not silently repacked or reused.
The existing copy saved-control and hash 32/33/34 ABIs are unchanged.

Resume checks performed ∈ {0,1} and joins that exact pending record and
actual completion 34 with space 0/owner=frame. When performed=1 it consumes
the exact reserved zero stack
slot at t, writes the actual digest at completion clock T>t and emits
execution control at T+1. The result index is derived from the saved height,
not duplicated in the packet. Namespace/owner/ticket matching prevents a
code-hash or unrelated hash completion from substituting for the RAM hash.

One pooled pessimistic entry covers real gas/stack/geometry failure and a
completed hash with an undefined fetched successor. It binds memory_quote
and computed flags, zeroes inactive histories, and preserves actual effects
on completed execution. Genuine failure preserves PC/height/extent, clears
gas, emits an actual empty hash request and performed=0 pending packet;
resume ignores that digest and has wholly zero stack tuples. Completed
execution uses performed=1, writes the real digest and only then enters
shared fault. The full fork OpcodeDefined table rejects every defined
successor from this completed rare choice.

## First actual proof gate and ownership

The leaf would own Sha3/Sponge source files and private normalization/padding
fragments; it would not edit Keccak source/adapter, copy engine, CALL or frame
ABIs. Only the packed pending-message channel requires root reservation.
The [existing adapter's total 2^20-invocation limit](https://github.com/morgana-gpt/zoltraak/blob/6dfe433b9f3f06017212e1c15533e3b6a97a2ac4/src/word_chiplets/keccak.rs#L12-L16) remains an explicit
experimental capacity bound; this proposal does not imply arbitrary full
block execution without later chunking/admission for that bound.

The bounded gate must prove an actual SHA3 → digest-consuming opcode → STOP
chain, with real RAM histories, actual charging-helper receipts, absorption,
Keccak and resume. Use independent byte-oriented Keccak-256 references and
known vectors, not hashlib.sha3_256. Cover length 0/135/136/137, two full
blocks, short/medium bucket boundaries, every q, and q=3 residual 0/1/7 with
RAM paid exactly through the requested end. Test that untouched bytes and
inactive MAX-valued advice do not require out-of-range histories. Fresh
false proofs should change an absorbed byte, endian order, suffix/final bit,
reserved result, quote, cursor ownership, midpoint/result or completion;
omitting the exact-rate padding permutation must fail. The boundary remains
explicit initial/final control, stack/RAM/code and admitted input authority;
there is no transaction, MPT/state-root or full-block completeness claim.
