# Actual nonce and gas-limit byte decoding

This source adds a bounded unsigned byte-view reader and uses it to remove independent nonce/gas values from the counted type-2 header interface. It preserves the existing RLP reader, data counter and arithmetic implementations. No chiplet family, resource channel, signature result or transaction-admission authority is added. Both new Lean modules compile, and all twenty-four prior source records are unchanged. A complete 131,360-byte proof passes, including the real input and 266 independent byte-view cases; ten actual false proofs reject.

## Definition: bounded unsigned byte view

A bounded unsigned byte view consists of an admitted immutable-input owner, exact image end E, selected start s and complete byte length n. It requires 0 ≤ n ≤ 8 and s + n ≤ E without unsigned overflow. Its value is the ordinary big-endian unsigned integer represented by those n bytes. For n = 0 the value is zero and s may equal E. A generic byte view may contain leading zero bytes; canonical RLP integer minimality is separately established by the actual header caller.

The callable is `input_uint64_view(owner, E, s, n, clock) → (next_clock, value)`. The next clock is the checked integer clock + 1. The output is the complete 64-bit value; high bits are neither projected away nor guessed through a host-decoder predicate.

## Definition: source conformations

An empty conformation checks s ≤ E and returns zero without any input-cell read. Four nonempty conformations handle the checked whole-word alignment q = floor((s mod 32)/8). Every conformation accepts all lengths one through eight. There are no separate length-specific bodies.

The first input cell contains s. Alignments zero through two require only this cell and have no physical next-cell advice or history tuple. Alignment three may cross into the next physical cell. Its crossing flag is true exactly when (s mod 32) + n > 32. Every coordinate and consumed limb of the inactive next interaction is masked to zero. Thus a view can end at the exact image boundary without declaring an extra sentinel cell.

If the selected bytes remain in the first cell but the virtual eight-byte funnel extends beyond it, the unavailable tail is zeroed. That tail is discarded by right alignment and cannot affect a selected result byte. The fixture includes arbitrary maximal inactive payload and timestamp values to challenge this boundary explicitly.

Every actual cell read authenticates its owner, physical index, previous timestamp and four-limb value. Previous timestamps are strictly before clock. Readonly histories preserve their value and advance to clock. Empty views advance the caller clock without creating a resource interaction.

## Definition: one-limb byte funnel

For residual byte coordinate r in 0 through 7, let A be the current 64-bit physical limb and B its following limb. A bounded left funnel produces the eight network-order bytes starting at s: `aligned = ((A << (8r)) mod 2^64) XOR (B >> (64−8r))`, with the B contribution zero when r = 0. A bounded right alignment then yields `value = aligned >> (8·(8−n))`.

The source uses one single-limb shift-chain operation and one scalar shift operation. Both lower to the existing mask, bit-conjunction and field-multiplication constraints. The shift amounts are explicitly bounded by the byte-coordinate and complete-length checks. It does not introduce a generic Boolean barrel shifter or a new proof primitive.

## Definition: nonce/gas counted-header caller

The new caller obtains the existing canonical type-2 result tuple. The nonce view occupies slots 3/4 and the gas-limit view slots 9/10. It calls the actual unsigned reader for those exact spans and feeds their returned complete values to the counted arithmetic bridge. Its logical arguments exclude nonce and gas limit. Physical words carrying these values are bound helper-result advice, rather than independent public scalar assumptions.

The original type-2 and counted-header aliases remain available with their prior meaning. The stronger caller has a distinct callable name, so a weaker old alias cannot implement its new claim accidentally. RLP's integer-width and minimality checks remain unchanged; the byte reader supplies the complete values they identify.

## Original real input and clock order

For the unchanged RSP transaction zero of mainnet block 18,884,864, the nonce payload is [6,8), encoding 20,207, and the gas-limit payload is [21,24), encoding 198,737. The actual parser reads occur at clocks 100 through 113. Nonce reads at 114 and gas at 115, with each receipt returning the next clock. The data-count request is then issued at 116, the three actual data-cell reads occur at 117, 118 and 119, and completion is at 120. Empty scalar views would still advance this sequence without a source read.

The connected gate preserves the actual data span [52,111), Z = 2 / N = 57 and the existing fee/gas results. Independent unsigned-reader cases cover every nonempty byte offset/length combination, empty/end-boundary views, full 64-bit maximal values, crossing into a partial next cell and ignored next-cell advice. Strong scalar-forgery controls recompute valid local fee equations and public results for false nonce/gas values. Every local relation passes in those two attempts, while the complete proofs reject them against the actual byte-view receipts.

The empty body has six primary words, alignments zero through two each have twenty-six, and alignment three has forty-four. The stronger counted-header caller has sixty. These are actual compiled layouts. Length nine, high length bits, selected ranges beyond the exact image, an empty view past the image, altered loaded values/owners, missing gas implementation and changed admitted input words are rejected by actual false-proof gates.

Other integer decoding, access-list child traversal/counts, chain equality, signature scalar rules/recovery, state eligibility, affordability/prepayment, root launch and settlement remain separate. The source block retains its original Shanghai profile; an actual byte-decoding proof is not an Osaka block-validity claim. This gate has no throughput or gas-per-second objective.
