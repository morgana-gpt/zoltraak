# Concrete circuit efficiency review

Start the next optimization pass with the
[deferred design-review backlog](Concrete-optimization-backlog.md).
[OPT-002](Concrete-optimization-backlog.md#opt-002-hot-context-size-and-encoding)
is a high-priority audit of every hot-context field, width, placement and
packing choice, including its repeated per-opcode transport cost.
[OPT-001](Concrete-optimization-backlog.md#opt-001-zero-padded-execution-code)
records zero-padded execution code in place of per-fetch EOF checks. The first hot-control packing slice is
[implemented and measured](Concrete-hot-control.md); code padding is being
developed separately. The current CSVs include packed control. The historical
comparisons below retain their original before/after scopes.

The [catalogue](Concrete.md) counts physical component IDs. The [cost table](Concrete-costs.csv) reports the actual compiled Boolean rows, Boolean matrix terms, witness words and permutation ports. A Boolean row can be a product equation or a linear zero constraint. Row counts include checked input bounds and dispatch guards. Counts for a coordinator exclude visits to its callees; those visits must be included in execution costs.

## Scalar carrier and arithmetic width

A scalar carrier is one 64-bit word in a permutation tuple. Its arithmetic width is the number of bits used by the circuit that computes with it. These need not coincide. Reducing the arithmetic width requires either explicit constraints on the other carrier bits or an invariant supplied by a linked producer.

| Value | Current arithmetic width | Reason or remaining work |
|---|---:|---|
| EVM stack value, jump destination, calldata index | 256 | The opcode receives an arbitrary EVM word. Reject or handle its high bits before using a smaller address. |
| Stack height | 11 | Heights 0–1024 fit. Packed control uses an 11-bit slice; components retain their operation-specific bounds. |
| Jump bitmap word | 32 | One flag for each of 32 code bytes. The authenticated declaration fixes the other value bits to zero. |
| Ordinary opcode dispatch | 8 | Literal fetched byte; the separate fault sentinel is 65536. |
| Gas | 32 | The agreed message profile admits initial frame gas < 2³². Packed control uses a 32-bit slice; computed producers check the bound. |
| Clock and resource timestamp | 64 | Narrowing requires a bound on the complete resource trace. |
| PC and code size | 64 | Narrowing requires an explicit code bound. The PC bound must also cover truncated PUSH and its outgoing cursor. |
| Paid memory extent | 21 | C(2²¹) exceeds the entire admitted initial gas budget. |
| Nonempty affordable byte operands | 26 | Larger ranges cannot be paid for under the initial budget and paid-memory invariant. Empty ranges retain unrestricted offsets. |

The [scalar circuits](../ZoltraakEVM/ZkEvm/Circuit/Scalar.lean) use affine sum bits and one Boolean product per carry. Unsigned comparison computes the final borrow directly. Nonzero checks use OR reduction. An active read requires previous timestamp < current clock, avoiding construction of current clock − 1. These constructions are applied to arithmetic, memory, stack, PUSH, environment and calldata components, and to copy, journal and node-hash bookkeeping. ADD/SUB opcode bodies also use the explicit ripple construction. The older standalone arithmetic helpers retained for comparison still have their original expression-based circuits.

## Measured opcode changes

These rows record the earlier scalar-width pass, before the byte-only dispatch change below. They are per physical component, without workload frequency weighting. Memory operations in the table stay within paid memory and have no charge-helper call.

| Component | Before scalar pass | After scalar pass |
|---|---:|---:|
| ADD | 3,156 | 1,231 |
| SUB | 3,410 | 1,231 |
| LT | 3,414 | 1,232 |
| ISZERO | 2,209 | 1,157 |
| DUP family | 2,359 | 1,031 |
| SWAP family | 2,658 | 1,108 |
| PUSH, one word | 3,862 | 2,838 |
| PUSH, general | 8,353 | 6,643 |
| JUMP | 1,917 | 739 |
| JUMPI | 3,202 | 1,528 |
| Environment getter family | 2,251 | 1,102 |
| CALLDATALOAD | 7,767 | 5,519 |
| MLOAD, aligned within paid memory | 2,649 | 1,360 |
| MSTORE, aligned within paid memory | 3,088 | 1,434 |
| MSTORE8, within paid memory | 3,894 | 2,231 |
| General memory growth helper | 8,198 | 3,121 |

Resource components also shrink: a full node-hash visit uses 941 rows plus native Keccak, its final visit uses 1,822 plus its callee, and an aligned full-word copy visit now uses 984 after eliminating whole-tuple inactive masks and narrowing the loop indices/count. The [copy review](Concrete-copy.md#full-word-command) reports the additional fragment and planning costs.

## JUMP attribution

Before the scalar pass, successful JUMP used 1,917 Boolean rows. The following attribution ends at the scalar pass's 739 rows, before byte-only dispatch reduces it to 683. It counts a shared gate once, in output dependency order, and includes the final guard constraints and port selectors.

| Work | Previous rows | Revised rows |
|---|---:|---:|
| Gas subtraction, stack update and gas/stack bounds | 493 | 50 |
| Stack and bitmap timestamp ordering | 507 | 128 |
| Clock increment, nonzero and overflow checks | 250 | 63 |
| Destination bounds, bitmap selection and PC increment | 540 | 351 |
| Guard and dispatch assertions | 63 | 62 |
| Outgoing bitmap timestamp selector | 64 | 0 |
| Explicit high-bit bounds on stack-height and gas carriers | 0 | 85 |
| Total | 1,917 | 739 |

Bitmap selection itself uses 31 binary selectors and one conjunction with the destination bounds. It accounts for 32 rows in both versions. The previous subtraction expression used two additions. Several comparisons also constructed a widened difference. This generated much of the bookkeeping cost.

A successful JUMP requires a valid destination, so its bitmap read is always active. Its outgoing timestamp is therefore the current clock directly. Pessimistic JUMP still handles inactive reads. JUMPI retains its conditional raw-code fetch and bitmap access. No range or timestamp requirement is removed: timestamp < clock also excludes a zero clock on a successful read, and the pessimistic source-failure path retains an explicit nonzero-clock check.

## Byte-only opcode dispatch

Ordinary execution-control messages now carry exactly the fetched opcode byte.
All conformations of an opcode consume that same byte. Dedicated bodies use a
constant incoming byte; shared bodies use a canonical computed byte and check
family membership. The choice of physical matrix is implicit in the accepted
PermCS execution. Cached CALL/CREATE continuations and initial child dispatch
use this same convention. The shared fault label remains 65536.

This comparison precedes the later native-precompile additions. Compared on
the same 443 physical component names, this removes 7,795 Boolean
rows, 11,491 Boolean matrix terms and 111 witness words. It removes next-label
byte equality and upper-bit bounds, family-label high-bit pins and the former
child conformation checks. Retained private argument slots are ignored and
pruned; they cannot alter the emitted dispatch. No physical component is added
or removed by this change.

| Component | Before byte dispatch | After byte dispatch |
| --- | ---: | ---: |
| ADD | 1,231 | 1,175 |
| JUMP | 739 | 683 |
| JUMPI | 1,528 | 1,472 |
| DUP family | 1,031 | 915 |
| SWAP family | 1,108 | 992 |
| PUSH, one word | 2,838 | 2,723 |
| Environment getter family | 1,102 | 990 |
| MLOAD, aligned within paid memory | 1,360 | 1,304 |
| CALL/CALLCODE preparation within paid memory | 3,107 | 2,995 |
| CREATE/CREATE2 preparation within paid memory | 2,458 | 2,346 |

This is the [PermCS control interface](Concrete.md#constraint-system-level),
with witness-dependent matched message labels. It is not claimed to be the
image of an RCS interface requiring witness-independent call sets.

## Memory charge width

For a paid extent w, define C(w) = 3w + floor(w²/512). If old = o, new = n ≥ o, d = n − o and r = o² mod 512, the exact expansion charge is 3d + floor((d(n + o) + r)/512). The small remainder product uses only nine-bit operands.

The former 64-bit-gas profile used a 37-bit difference and a 38-bit sum. The agreed profile now admits initial frame gas < 2³². Its general growth helper uses a 21-bit difference and a 22-bit sum, with a 43-bit product result and a 35-bit cost. The cost keeps its high bits until affordability is checked against 32-bit remaining gas. Explicit bounds check the old and new extents and the 26-bit byte operands. One-word growth retains its separate nine-bit-square helper. There are six successful conformations each for MLOAD and MSTORE and three for MSTORE8; exceptional handling remains shared.

A low remaining-gas value alone does not justify narrowing the old extent. The required invariant is C(old) + remaining gas ≤ initial frame gas < 2³². Frame entry must bind its gas through the concrete `frame_gas_admit` kernel, initialize paid memory to zero and preserve this invariant. CALL and constructor entry bind their gas and initialize paid memory to zero. [Root frame entry](Concrete-root-call-entry.md) establishes those initial conditions; the preservation proof remains open. Opcode components and the memory charge helpers already check the high gas-carrier bits explicitly. Source-failure memory components pass zero chargeable gas to the exceptional quote, avoiding an underflowed base charge in that call.

### General-growth row attribution

Status: **probably needs improvement**. This marker concerns the general-growth multiplier and its small remainder square; it does not block the remaining component-library implementation.

Before the specialized remainder-square pass, the general-growth helper had
3,121 Boolean rows. A staged compilation of that expression gave the following
attribution. It excludes any opcode component that calls the helper.

| Work | Rows |
|---|---:|
| Main 21×22-bit product | 1,969 |
| Gas, old-extent and byte-operand carrier bounds | 535 |
| Nine-bit square modulo 512 | 149 |
| Extent/rounding arithmetic, difference, sum, growth and nonempty checks | 233 |
| Remainder correction, linear/total charge and gas subtraction | 230 |
| Final guard equations | 5 |
| Total | 3,121 |

The [remainder implementation](../ZoltraakEVM/ZkEvm/Circuit/Memory.lean)
now uses the integer-square identity: diagonal bit i contributes at 2i and
an unordered pair i < j contributes at i + j + 1. Contributions above bit 8
vanish modulo 512. Sixteen distinct pair products form five rows, which are
compressed to two before one final ripple sum. The standalone remainder drops
from 149 rows / 630 terms to 31 rows / 184 terms. This is integer squaring,
not squaring in the circuit's coefficient field.

| Helper after square and product specialization | Boolean rows | Matrix terms | Witness words |
|---|---:|---:|---:|
| `memory_grow` | 1,968 | 31,035 | 33 |
| `memory_grow_one` | 354 | 1,187 | 6 |
| `memory_quote` | 2,334 | 34,008 | 46 |

The main 21×22-bit product now forms 21 masked shifted partial products and
reduces them with balanced pairs of ripple sums. Five rounds reduce the
summand counts 21 → 11 → 6 → 3 → 2 → 1. The exact result fits 43 bits.
This construction removes conditional whole-width additions without expanding
a long sequential affine sum into every later constraint.

The choice follows compiled whole-helper costs, with the specialized square
in each candidate. A carry-save tree gave 2,002 rows / 37,838 terms; sequential
ripple accumulation gave 1,934 / 90,521. Balanced ripple pairing gave
1,968 / 31,035 and improves both the former 3,121 rows and 34,267 terms.
The three helpers together drop from 7,084 rows / 73,204 terms / 123 witness
words to 4,656 / 66,230 / 85.

These changes add no component, call, tuple word or dynamic visit. Every
input, output and immediate gas-charge check is retained. The subtraction
and its final gas-borrow check share their carry chain, so the final borrow
adds no separate product rows in the earlier attribution.

## Remaining review

The current pass addresses scalar arithmetic and reductions across the existing components. Larger costs remain in variable-width PUSH packing, unaligned word selection, conditional JUMPI and the generic quadratic charge. The [memory review](Concrete-memory.md#alignment) now uses one funnel window for MLOAD and one rotation with complementary masks for MSTORE, including their shared pessimistic bodies. Across those eight bodies this removes 11,807 rows, 78,328 terms and 185 witness words without adding components or visits. The measured fixed-offset alternative remains unregistered because it trades lower per-visit cost for 180 additional IDs and roughly 1.05 million static terms. A possible further JUMPI split would give zero-condition fallthrough its own small component; this is not implemented in the current table. Pure integer multiplication also needs a backend-cost decision: its [complete call-tree costs](Concrete-integers.md#execution-cost) are substantially larger than its coordinator rows.

Constant scalar increments retain the standard bitblaster construction: measurement found that the generic explicit ripple expression produced larger constant-increment circuits. Variable additions use the smaller measured construction.

The generic cold-frame declarations remain a review item. A thirteen-key
resource uses the [shared scratch family](Concrete-declarations.md): one
eight-key batch, five singletons and an anchor, adding 2,985 rows and seven
visits beyond launch itself. The initial 16/1 plan used 3,419 rows and fourteen
visits. The previous eight-key/five-key family used 3,874 rows and
three visits. Static matrix savings therefore come with extra transport and
scheduling work on this short-resource case, as quantified in that review.
Fusing those declarations with launch and its promised final field records
could avoid sorting known keys; that optimization is not implemented yet.
Empty-code CALL completion already avoids the allocation, initialization and
these declaration visits entirely.

No new refinement proofs or example/test theorems are added by this pass. The [proof boundary](Concrete.md#proof-boundary), code authentication, root frame initialization and global permutation-linking obligations remain explicit.

## Shared variable-window stage order

The [copy window](../ZoltraakEVM/ZkEvm/Circuit/Copy.lean) applies conditional
fixed shifts from 128 down to 8 bits before selecting its upper 256 bits.
The selected bytes are unchanged; the reversed stage order makes more
intermediate mux outputs unused. The standalone window drops from 2,064
rows / 15,360 terms / 42 witness words to 1,488 / 11,328 / 33.

Nine active callers together save 4,992 rows, 34,560 terms and 78 witness
words. They are the three successful unaligned MLOAD bodies, pessimistic
MLOAD, three copy-fragment bodies, generic final Keccak alignment and
pessimistic BLAKE2F round decoding. The unused pure copy-tail helper saves a
further 576 rows and 4,032 terms. Fixed-alignment paths remain wiring.
No caller adds a port, component or visit.

## Byte-slice Keccak boundaries

The [slice service](Concrete-keccak-slices.md) uses fixed byte wiring in its thirty-two full-block components. A 136-byte block costs 745 Boolean rows at offsets 0–24 and 868 at offsets 25–31, plus its distinguished Keccak-f visit. The last seven offsets read six source words; the others read five. Keccak-f has no Boolean permutation circuit in this catalogue.

The final wrapper costs 189 rows for zero remaining bytes, 1,089 at byte offset 0, 1,098 at 8, 1,097 at 16, 1,099 at 24, and 6,946 at other nonzero offsets. Each of these additionally calls the 1,666-row final-padding helper and one distinguished permutation. Three extra fixed-lane IDs eliminate the generic shifter on the common 8/16/24 boundaries: a code hash starting at byte zero reaches only offsets 0, 8, 16 and 24 after full blocks.

The generic final's variable EVM-word alignment remains **probably needs improvement**. It is paid once per hash, and no full block pays this shifter. The [opcode layer](Concrete-keccak-opcode.md#definition-5-physical-components-and-cost) separately reports entry, gas-helper and resumption rows. Empty opcode input uses its known digest and incurs no hash-service visit.

## Native hash/precompile costs

[SHA-256 and RIPEMD-160](Concrete-hash-precompiles.md) share their 64-byte input
loaders and padding service. Full blocks cost 507 rows when aligned and 572
when unaligned, plus the 65-row compression join and the actual pure kernel:
26,880 rows for SHA-256 or 23,904 for RIPEMD-160. The generic final tail costs
4,984 rows once per job and is marked **probably needs improvement**. Empty
first padding and second padding use separate fixed loaders without source
access; exact multiples of 64 avoid the generic alignment shifter.

[BLAKE2F](Concrete-blake2f.md) uses ten fixed schedule-phase components, each
with 3,170 rows: 3,072 for 48 sparse modulo-64 additions, 65 for the advancing
clock and 33 for the checked 32-bit remaining-round decrement. The input
loader costs 1,075 rows at offsets 0–11 or 1,198 at offsets 12–31; finalization
costs 194. A twelve-round aligned call therefore costs 39,309 Boolean rows
across fourteen visits, before resource declarations and caller entry/return.
The full implementation uses no unbounded local compression predicate.

Root native identity returns a stable immutable view without a RAM snapshot.
Its successful body costs 556 rows and supports the complete gas-affordable
length domain, through 45,812,984,320 bytes. Its quote retains 33 bits before
comparison with 32-bit gas. Root hash prices similarly retain all their high
bits before affordability, with 34-bit SHA lengths and 31-bit RIPEMD lengths;
full-length out-of-gas paths authenticate every descriptor length bit.

SHA/RIPEMD child entries now use computed canonical 32-bit gas fields in their
native receive ports and compute with that value throughout. Removing the
former full-carrier comparisons and upper-gas pins saves 64 rows in each of
those four bodies. The same method is used by the new root wrappers.

## Trie primitives

[Secure-key hashing](Concrete-trie.md#definition-1-secure-path-and-prefix)
uses fixed 20/32-byte preimages. Their padding and conversion between EVM
limbs and Keccak lanes are static wiring. Address hashing adds 32 Boolean
rows for the 160-bit input bound; slot hashing adds none. Each still costs
one distinguished Keccak-f visit. Neither pays the generic variable-tail
padding helper.

The [six codecs](Concrete-trie-codecs.md#implementation-cost-and-focused-execution-evidence) reuse per-byte
nonzero flags and bounded shifts. The wide integer encoder costs 1,802 rows
instead of its first 3,489-row version; the nonce encoder costs 314 instead
of 573. Child-reference outer decoding costs 737 rows. The four authenticated
outer-header readers cost 137–203 rows and do not parse complete nodes.
These local costs exclude the enclosing [paired traversal](Concrete-trie-work.md) and its visit counts.

The [account-value codecs](Concrete-trie-account.md) cost 6,795 encode rows
and 6,386 decode rows. Narrow balance-header reads, end-aligned payload
selection and trimmed byte windows reduced the first decoder's 7,975 rows
and 150,396 terms to 6,386 rows and 61,187 terms. Fusing balance alignment
reduced encoding from 7,264 to 6,795 rows, while terms increased from 84,600
to 89,230. Root-suffix alignment remains **probably needs improvement**;
its standalone encoder/decoder windows use 3,907/3,624 rows. Those standalone
figures are not additive decompositions of the complete shared netlists.

Node allocation now uses the global fresh-owner channel and checks that its
owner is nonzero. This adds 64 rows to the start matrix, removes the obsolete
per-run allocator anchor and prevents cross-run memory aliasing. Final digest
conversion to EVM byte/limb order is wiring and adds no rows. A composable
hash opening must leave its memory endpoints available to later parser reads;
closing declarations immediately after hashing is only a standalone boundary.

Local node parsing adds 36 branch bodies and 45 empty/path bodies.
Their definition totals are 13,566 and 17,091 Boolean rows, respectively;
shared codec visits are additional execution costs. Buffer fields use static
byte wiring in 32 alignment conformations. Literal reference windows cost
1,414 rows for a branch field or 1,411 for an extension, plus the 737-row
reference decoder, and remain **probably needs improvement**.

Decoded references use one typed channel flag 78 history carrying kind, length and
payload together. This halves cache send/receive messages compared with the
initial two-word cache and keeps metadata/payload at one timestamp without
additional arithmetic constraints. Inline opening uses 148 rows and one fresh
view ID; its bytes remain literal and require no RAM snapshot or hash visit.
An unreachable literal long-value body is omitted because a node of at most
31 bytes cannot contain a value of at least 56 bytes. Full digest claims are
preserved through hash completion, header and parsed summary by wiring.

Private node clocks still use 64-bit carriers and comparisons. The current
hash/header/branch pipeline needs at most 23 clock values before any later
raw-value clients; path parsing needs at most eight. Narrowing those clocks
is a further review target once the traversal's remaining raw readers and
lifetime contract are fixed.
