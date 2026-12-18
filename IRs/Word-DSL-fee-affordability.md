# Pure fee affordability and gas-only debit

`transaction_fee_affordability_debit` checks funding for maximum gas cost plus message value, then computes the balance after the effective gas charge. It is a pure arithmetic callable: balance, prices and message value are explicit arguments, rather than authenticated account/header state. It does not issue transaction authority, write an account, transfer the message value or perform actual prepayment.

The logical argument order is `(gas, max_fee_0…3, effective_price_0…3, message_value_0…3, balance_0…3)`. Each four-limb integer is unsigned and little-endian. The gas amount is constrained to 32 bits by both actual product receipts. Ten private advice words contain the two complete five-limb products; they are excluded from the logical argument projection. The return is `(upfront_charge_0…4, remaining_balance_0…3)`. [Input and private-product definitions](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/ZoltraakEVM/ZkEvm/WordDsl/FeeAffordability.lean#L14-L40), [result and receipt projections](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/ZoltraakEVM/ZkEvm/WordDsl/FeeAffordability.lean#L55-L64).

## Complete integer checks

Two actual `gas_price_product` calls bind Cmax = gas·maxFee and Cpaid = gas·effectivePrice. Both return all five limbs; no host-supplied product is trusted. The consumer enforces effectivePrice ≤ maxFee using a complete four-limb unsigned comparison. It adds `[messageValue_0…3, 0]` to Cmax in five limbs and rejects when `[balance_0…3, 0]` is smaller than that complete sum. Thus a nonzero high maximum-cost limb or a carry above bit 255 cannot turn into an apparently funded low 256-bit amount. [Arithmetic and assertions](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/ZoltraakEVM/ZkEvm/WordDsl/FeeAffordability.lean#L41-L54), [actual product calls](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/ZoltraakEVM/ZkEvm/WordDsl/FeeAffordability.lean#L62-L64).

The inherited product bound gives Cmax < 2²⁸⁸. Message value is below 2²⁵⁶, so Cmax + value < 2²⁸⁹ < 2³²⁰. The five-limb addition therefore cannot wrap under accepted receipts. All comparisons retain the full fifth limb.

For a funded invocation, effectivePrice ≤ maxFee and gas ≥ 0 imply Cpaid ≤ Cmax ≤ Cmax + value ≤ balance < 2²⁵⁶. The consumer also explicitly requires `paid_cost_4 = 0` before using its low four limbs for the debit. Subtracting Cpaid from balance cannot borrow under those accepted constraints, so the existing modular four-limb subtraction computes the ordinary integer difference. The complete five-limb charge is still returned, with its high limb constrained to zero. Message value is reserved by the funding check and is not subtracted by this helper.

For example, gas 10, maximum price 9, effective price 7, value 100 and balance 190 are funded because 10·9 + 100 = 190. The returned charge is 70 and remaining balance is 120. A later message-value transfer is a separate state transition. [Independent integer oracle](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/benchmarks/word-chiplets/rlp-header-replay/make-affordability-fixtures.py#L20-L53).

## Per-invocation materialization

| Component | Physical primary words | Named words | Arithmetic image words |
| --- | ---: | ---: | ---: |
| Affordability/debit consumer | 49 | 38 | 105 |
| Maximum-cost product body | 108 | 108 | 365 |
| Effective-charge product body | 108 | 108 | 365 |
| Complete three-visit composition | 265 | 254 | 835 |

These are per invocation counts before callable/resource transport images, linking and any declarations. The consumer has 17 logical inputs, ten private product-result words and eleven named instruction results. Its eleven unnamed compiler auxiliaries are the comparison difference limbs and discarded final add/subtract carries. Its arithmetic calls are 18 AddCarry64 and five FieldMul operations: four adds for price comparison, five for the complete funding sum, five for the funded comparison, four for the debit, two Boolean comparison checks and three equality assertions. No new chiplet, channel, source-schema operation or fast conformation is introduced.

## Executable gate and reproduction

The isolated export contains 44 source bodies and preserves every previous 43-body record exactly. One complete 184,016-byte proof accepts 328 independently computed funded cases, including all 256 individual price bits, maximal affordable prices and gas, zero-gas cases, full message values, deterministic random funded balances and the worked gas-only debit example. The original RSP gas/price pair is exercised with an explicit funded balance; this is not a newly authenticated header/account composition.

Fourteen generated false proofs reject. Nine failure cases cover effective price above the maximum, high products that cannot fit a 256-bit balance, the complete cost-plus-value sum crossing bit 256, insufficient gas/value funding and gas outside 32 bits. Four additional forged product-receipt cases recompute all local arithmetic and public results; every local body is valid, while the actual full-product receipt fails to match. One of these forgeries removes both real high product limbs. An altered public remaining balance also rejects. [Complete proof and forged-receipt checks](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/benchmarks/word-chiplets/rlp-header-replay/affordability-replay.rs#L66-L85).

The from-Git wrapper rebuilds 19 Lean modules, checks the unchanged previous export and all frozen runtime-library hashes, and reproduces all six source/fixture/raw-frame/public-boundary/proof/report files byte-for-byte. Raw physical frames remain outside Git for later same-witness backend comparisons. This gate is an executable arithmetic composition; it reports no transaction-validity or throughput result.

Actual header-to-argument binding, sender identity/signature recovery, authenticated account balance and nonce, account debit, transaction authority, message-value transfer and settlement remain separate producers/consumers. The arithmetic callable provides no admission authority flag.
