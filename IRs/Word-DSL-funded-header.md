# Actual type-2 header with conditional funding arithmetic

`type2_funded_header` binds the existing byte-derived type-2 header to the pure affordability/debit consumer. Its balance is explicit caller context. This proves arithmetic against that supplied balance; it does not authenticate an account balance, debit account state, recover a sender, check a signature or issue root/transaction authority. The original Shanghai fixture provenance is retained, and no full transaction-validity claim is made.

## Interface and direct composition

The logical arguments are the unchanged fourteen `type2_access_counted_data` arguments followed by four little-endian balance limbs. The existing fourteen consist of remaining block gas, four base-fee limbs, four expected-chain limbs and `(run, count_ticket, input_owner, envelope_end, base_clock)`. No gas limit, price, message value, product or receipt result is added as a logical argument. Base fee, chain and block gas remain conditional context alongside the balance. [Argument and private-input construction](https://github.com/morgana-gpt/zoltraak/blob/2b8980c179b64bbabf3f3d39427f78ec76bc1021/ZoltraakEVM/ZkEvm/WordDsl/Type2FundedHeader.lean#L16-L28).

The new source directly extends the existing header source. It retains every prior instruction, assertion, actual RLP/view call, access-list recursion and data-counter request, then appends one actual affordability call. Its arguments are the already byte-bound private gas limit, all four byte-bound maximum-fee limbs, all four checked effective-price limbs, all four byte-bound message-value limbs and the conditional balance. There is no second header/field decode to cross the older result interface. Both complete product receipts remain inside the existing arithmetic consumer. [Actual call and return wiring](https://github.com/morgana-gpt/zoltraak/blob/2b8980c179b64bbabf3f3d39427f78ec76bc1021/ZoltraakEVM/ZkEvm/WordDsl/Type2FundedHeader.lean#L18-L37).

The 26 return words preserve the complete previous seventeen-word prefix:

| Zero-based slots | Meaning |
| --- | --- |
| 0…4 | Nonce successor, execution budget, intrinsic gas, calldata floor, data length |
| 5…8 | Checked effective price, four little-endian limbs |
| 9…12 | Actual message value, four little-endian limbs |
| 13…16 | Actual chain identifier, four little-endian limbs |
| 17…21 | Complete effective gas charge, five little-endian limbs |
| 22…25 | Supplied balance less the effective gas charge, four little-endian limbs |

The appended result names are `upfront_charge_limb_0…4` and `remaining_balance_limb_0…3`. Message value is included in the full funding check but is not debited by this arithmetic. A future actual transfer is a separate state transition.

The coordinator has 90 named/physical primary words and no unnamed auxiliaries. Its 13-word increase over the old 77-word coordinator is exactly balance4 plus nine private child-return words. Local arithmetic is unchanged; the extra computation is linked through the new child call. The older 17-result callable remains unchanged. All 44 previous isolated source-export records remain exact in the 45-body export. No new chiplet, channel or source-schema operation is introduced.

## Actual bytes, histories and clock behavior

The original 964-byte signed envelope is unchanged. A single actual header parse supplies its field spans; each selected scalar is decoded once. The access-list traversal still derives A = 5 and K = 20. Intrinsic gas remains 71,920, execution budget 126,817, maximum/effective price 54,387,353,197 and message value 1,510,139,554. The funding consumer uses the actual full gas limit 198,737, not the smaller execution budget.

On those original bytes, access traversal ends at clock 161, data reads use 162/163/164 and count completion is 165. Pure product/affordability receipts perform no resource interaction and do not advance the readonly clock. The independent replay also builds canonical high-price/value envelope variants. Their shifted actual data spans may occupy a different number of cells; the same counter follows that actual span. For example, the high-price variant's data begins at 100 and takes two cells, yielding reads 162/163 and completion 164. The source/counter behavior is unchanged. [Actual-span fixture planner](https://github.com/morgana-gpt/zoltraak/blob/2b8980c179b64bbabf3f3d39427f78ec76bc1021/benchmarks/word-chiplets/rlp-header-replay/make-funded-fixtures.py#L42-L84).

The synthetic variants retain the original signature fields without re-signing. They exercise actual canonical input bytes and arithmetic; they are not represented as historical or signature-valid transactions. The fixture records distinguish them from the untouched original signed envelope and keep the pinned corpus commit/hash.

## Complete proof and rejection controls

One complete 169,896-byte proof accepts five actual-byte cases: the unchanged original envelope with a funded explicit balance, the same original bytes with a consistently changed conditional balance, a funded high maximum/effective price, a high maximum price with low actual effective price, and a high message value. The second case is a valid different conditional statement, since the public balance context changes consistently with the arithmetic.

Ten generated false proofs reject. Four genuine failure cases bind actual bytes while testing one-unit underfunding, full 32-byte prices whose products cannot fit a 256-bit balance, a high maximum-fee reservation despite a small effective debit, and an actual maximum-cost-plus-value sum crossing bit 256. Six further cases retain locally valid bodies and recompute all affected arithmetic/public results while forging a maximum product, paid product, child effective price, child balance, decoded maximum fee, or both complete high products. The child-balance forgery keeps the public conditional balance fixed, so the actual receipt—not an invented account-authority claim—rejects it. [Full proof and forged-receipt controls](https://github.com/morgana-gpt/zoltraak/blob/2b8980c179b64bbabf3f3d39427f78ec76bc1021/benchmarks/word-chiplets/rlp-header-replay/funded-replay.rs#L49-L73).

The exact from-Git wrapper rebuilds all 20 Lean dependencies, checks the unchanged earlier export and frozen runtime hashes, and reproduces all seven source/fixture/raw-frame/named-row/boundary/proof/report files byte-for-byte. Raw physical frames are retained outside Git for same-witness backend comparisons. This gate reports no throughput or complete transaction-validity result.

Remaining admission work includes signing-preimage/hash binding, signature scalar/recovery checks, authenticated block and sender/account context, actual nonce/account eligibility and state debit, warm-set population, root launch, message-value transfer and settlement. The appended balance arithmetic is conditional and supplies no admission authority flag.
