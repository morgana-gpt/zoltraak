# Actual full-width fee, amount and chain bytes

This source extends the checked nonce/gas pipeline with one unsigned 256-bit byte-view reader. Priority fee, maximum fee, transaction amount and chain identifier are bound to actual immutable-input histories. The stronger type-2 caller has no independent price-limb arguments or authorization count. Its expected-chain context is explicit and compared in full. Both new Lean modules compile; all thirty prior source records are unchanged. One complete 199,640-byte proof covers the real input and 1,036 independent byte views. Fourteen actual false proofs reject.

## Definition: full unsigned byte view

An unsigned byte view has an admitted owner, exact byte-image end E, selected start s and complete length n. It requires 0 ≤ n ≤ 32 and s + n ≤ E without unsigned overflow. The result is the ordinary big-endian unsigned integer represented by those n bytes, returned as four little-endian 64-bit limbs. Empty views represent zero and perform no resource read. Generic byte views permit leading zeros; the actual RLP integer caller enforces canonical minimality separately.

The callable is `input_uint256_view(owner, E, s, n, clock) → (next_clock, limb_0, limb_1, limb_2, limb_3)`. The next clock is checked clock + 1. Every result limb is bound; a five-byte price is not substituted for a generic scalar-only fee policy.

## Definition: one-window implementation

Five source bodies share that callable: empty and four checked start-word alignments. A single aligned 32-byte window reads one or two actual input cells and serves all four value limbs. The second cell is active exactly when (s mod 32) + n > 32. Otherwise every coordinate and consumed limb of that interaction is zero, even when the virtual window extends past an image boundary. No additional sentinel cell is assumed.

For a nonempty view, the source computes the complete ordinal n−1 without underflow and constrains that entire word to five bits. Thus n lies in one through 32; high length bits are not discarded. Three low ordinal bits determine one residual byte shift. The next two checked bits determine conditional one-word and two-word shifts, using eight field-multiplication mux words. The final four values are affine views of those intermediate results and need no extra result-word copies.

One shared residual mask serves the four-limb right shift. The word selections use canonical bit flags extracted from the checked ordinal. All operations use the existing window, mask, conjunction and field primitives. There is no new chiplet, Boolean barrel-shift circuit, length-specific component family or set of four redundant scalar reads.

Every actual input history binds the owner, physical index, previous timestamp and exact four-limb cell. Readonly values are preserved; active timestamps advance strictly. The empty case checks s ≤ E and advances the caller clock without a source interaction.

## Definition: stronger priced-field caller

The existing RLP return tuple remains unchanged. The actual priority view uses slots 5/6, maximum fee 7/8, amount 13/14 and chain 1/2. Nonce/gas retain the checked 64-bit reader and slots 3/4 and 9/10. The caller feeds the two complete price values to the existing counted arithmetic helper and returns the amount for later stateful prepayment.

The new logical arguments omit all independent priority/max-fee limbs and authorization count, as well as the already removed nonce/gas values. Type 2 has no authorization list, so its arithmetic receipt receives literal zero. Address/key access-list counts remain explicit inputs until real child traversal is implemented.

Expected chain identifier consists of four explicit caller-context limbs. The caller compares all four against the actual decoded chain. This proves conditional context agreement; it does not authenticate the origin of a block or chain configuration. The stronger caller returns the existing nine fee/gas outputs, then four actual amount limbs, then four actual chain limbs.

## Original input and clock sequence

The pinned RSP transaction zero of mainnet block 18,884,864 retains its original 964 signed bytes and Shanghai source profile. Priority and maximum fee both decode to 54,387,353,197; the amount is `0x5a02e6a2`; the chain identifier is one. Nonce and gas remain 20,207 and 198,737.

At parser base clock 100, the header reads finish at 113. The actual field reads occur at nonce 114, gas 115, priority 116, maximum fee 117, amount 118 and chain 119. Their receipts advance the clock monotonically. The data-count request is at 120, reads at 121–123 and completion at 124. The data view remains [52,111), Z = 2 / N = 57.

The independent gate covers every start offset and nonempty byte length, empty/end-boundary views, complete 32-byte values, high-only limbs and ignored next-cell advice. Strong forged-receipt cases recompute locally valid fee/public results for false prices; value/chain high-limb and phantom-authorization controls challenge the explicit interfaces. Every local relation passes in five such attempts, while the complete proofs reject the mismatched byte/authorization receipts. Expected-chain mismatch controls compare complete context values. Other controls reject excessive/high-bit lengths, out-of-image spans, altered actual words, missing reader implementations and a changed public high amount limb.

The empty reader uses six committed primary words; each of the four nonempty alignments uses sixty-six. The stronger counted-header caller uses seventy-five. The final value limbs are affine views of the residual/mux results, rather than additional committed output copies. These are compiled layout counts, with no new chiplet or protocol backend.

Access-list child traversal/counts, signature scalar/recovery rules, account/state eligibility, affordability and prepayment, root launch and settlement remain separate. These data/fee outputs are not transaction-admission authority, and the original Shanghai block is not relabeled Osaka-valid. No performance claim is attached to this correctness work.

## Published implementation and proof gate

The [logical input filtering and zero authorization argument](https://github.com/morgana-gpt/zoltraak/blob/f62ce18a62d2586382d46525e24b8301daaf2357/ZoltraakEVM/ZkEvm/WordDsl/Type2FeeValue.lean#L21-L42) remove the independent price/authorization-count assumptions from this type-2 caller. The [17-word return and actual reader receipts](https://github.com/morgana-gpt/zoltraak/blob/f62ce18a62d2586382d46525e24b8301daaf2357/ZoltraakEVM/ZkEvm/WordDsl/Type2FeeValue.lean#L78-L106) bind all fee/value/chain limbs to their original byte views. Expected-chain context is compared componentwise before any claim of successful results.

The source export SHA256 is `cffee9d7891e64bc8a1e82aaabbbcb660493f731a79baf0af90a70e5e7d42da1`; the original signed-byte image SHA256 remains `dc81355e857270fbf6ab2dc85ac1f895b0ee5d7457c550f59242b800960cbd51`. Source compilation, export, fixtures, driver, complete proof and rejecting controls passed manually and through the published from-Git wrapper. The wrapper rebuilt all fifteen Lean dependencies. All seven retained exports, fixtures, actual rows, public boundary, complete proof and report files are byte-identical, including every positive and rejecting outcome. The retained validation record pins both stages. Proof binaries and the larger row/fixture data remain outside Git.
