# Canonical RLP item-header replay

This gate uses the unchanged 964-byte signed type-2 transaction zero from RSP's public fixture for mainnet block 18,884,864. It also covers all twelve item shape/alignment bodies, kind variants, boundary crossing and fully masked absent next-word advice. The source corpus commit and original signed bytes remain pinned in the fixture generator. The original block profile is Shanghai; no Osaka block-validity claim is introduced.

The actual sources read namespace-2 input histories. Typed immutable-input providers bind every physical word to its exact admitted input fact and close the actual readonly timestamp histories. The type byte is read first, then the outer header and twelve ordered field headers at distinct clocks. The result is an exact field-view tuple, with integer-width/minimality, destination and parity checks. This is neither a host-decoder predicate nor a trusted admission flag.

From a checkout with Lean 4.36.0 and the separately supplied frozen T2 runtime:

```
python3 benchmarks/word-chiplets/rlp-header-replay/run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/rlp-header-reproduction \
  --mode proof
```

The wrapper compiles the six source dependencies, re-exports all sixteen source bodies, reconstructs deterministic fixtures from the pinned corpus object in Git, checks exact export/fixture/runtime library hashes, and compiles only the Rust replay driver. With an already exported source directory, `--sources PATH` skips the Lean step after checking the same export hash. The full runtime is not rebuilt. Generated proofs/binaries stay outside Git; Lean build files are ignored local build artifacts.

One aggregate positive proof and twenty-one actual false proofs exercise local canonicality/containment/overflow/type/width rules, actual byte facts and public field-view binding. The independent host planner supplies implementation choices and expected offsets. The DSL constraints, resource matching and explicit helper receipts verify them; the host planner has no authority to make a statement true.

The exact return tuple at base clock 100 is `[114,4,1,6,2,9,5,15,5,21,3,25,20,46,4,52,59,114,783,898,0,899,32,932,32,0]`. It is next clock, twelve start/length pairs in EIP-1559 field order, and is_creation. Data occupies return slots 15/16. No resource channel is reserved by these callable sources.

Access-list child traversal/counts, complete integer decoding, chain equality, signature scalar/order rules and recovery, state admission, fee purchase, root launch and settlement remain separate producers. A list's canonical header and contained byte length do not establish canonical children. The gate report contains no throughput or transaction-validity claim.

## Actual data counts and fee/gas composition

The counted replay extends the same history builder after the real RLP reads and before input declaration closure. It binds the parser's actual data view [52,111) and next clock 114 to an owned count request, actual input-cell reads at 115/116/117, completion 118, and the existing arithmetic receipt. Z = 2 / N = 57 is produced by those reads rather than trusted as a logical argument. Other scalar values and access-list counts remain explicit external inputs.

```
python3 benchmarks/word-chiplets/rlp-header-replay/counted-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/counted-header-reproduction \
  --mode proof
```

The wrapper exports twenty-four bodies and checks both original signed-envelope records refer to identical bytes. The original sixteen RLP/provider source records are unchanged. One complete 116,896-byte proof and seven actual false-proof controls pass; the strongest control recomputes valid local fee equations for forged Z = 3 / N = 56 and still rejects at the actual count-completion binding. All generated files stay outside Git, except ignored local Lean build artifacts. Scalar decoding, access-list children/signature/state admission and transaction validity remain outside this composition.

## Actual nonce and gas-limit values

The UInt replay extends the same parser/history/count builder with two actual byte-view reads. Nonce bytes [6,8) decode to 20,207 at clock 114; gas-limit bytes [21,24) decode to 198,737 at 115. Those values are removed from the stronger caller's logical arguments. Its count request moves to 116, data reads to 117–119 and completion to 120. Existing source aliases retain their earlier meaning.

```
python3 benchmarks/word-chiplets/rlp-header-replay/u64-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/header-u64-reproduction \
  --mode proof
```

Five reader bodies share one callable: empty plus four checked word alignments, with every length from one through eight handled in each nonempty body. Only alignment three can have a next-cell interaction, and only for an actual selected-span crossing. A one-limb funnel and bounded right alignment lower through existing mask/conjunction/field constraints. Generic byte views can contain leading zeros; RLP integer minimality remains checked by the actual header caller.

The thirty-body export preserves all twenty-four prior records exactly. One complete 131,360-byte proof covers the real nonce/gas/count chain plus 266 independent unsigned byte views. Ten generated false proofs reject. In two strong controls, nonce/gas arithmetic and public results are recomputed consistently for wrong scalar values, while the actual byte-view receipts still reject the claims. Other scalar decoding, access-list children/counts, chain/signature/state admission and transaction validity remain separate. No performance claim accompanies this gate.

## Actual full-width prices, amount and chain

The full reader uses one shared 32-byte window for all four limbs, rather than four scalar read jobs. Empty plus four start alignments cover every length zero through 32. A complete checked length ordinal, shared residual shift and two whole-word selection bits right-align the result through existing word primitives.

```
python3 benchmarks/word-chiplets/rlp-header-replay/u256-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/header-u256-reproduction \
  --mode proof
```

The stronger caller binds actual priority/max-fee/value/chain spans, removes independent price and authorization-count arguments, passes literal zero for type-2 authorization count and compares four decoded chain limbs against four explicit context limbs. It returns nine fee/gas outputs, then four amount limbs and four chain limbs. Context agreement is conditional; authenticated chain configuration is not supplied by this source.

The original 964-byte input keeps its exact signed bytes and Shanghai source profile. Field reads occur at nonce 114, gas 115, priority 116, maximum fee 117, amount 118 and chain 119; count request 120, reads 121–123 and completion 124 follow. All thirty old source records are preserved in the thirty-six-body export. One complete 199,640-byte proof covers the actual chain and 1,036 independent full-width views; fourteen actual false proofs reject, including five locally valid forged-receipt cases. Access-list traversal/counts, signatures, account/state, affordability/prepayment, launch and settlement remain separate. No throughput claim is made.


## Actual access-list structure and occurrence counts

The stronger callable obtains both access counts from actual RLP child traversal. Each entry is exactly `[20-byte address, list of 32-byte keys]`; fixed-width leading zeros, all-zero payloads and duplicates remain valid. Recursion checks full endpoints, strict cursor/clock progress and unsigned count overflow. The prior 36 source records are preserved exactly in the 42-body replay export. [Parser source](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/ZoltraakEVM/ZkEvm/WordDsl/Type2AccessList.lean#L25-L164), [stronger caller](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/ZoltraakEVM/ZkEvm/WordDsl/Type2AccessCounted.lean#L14-L47).

```
python3 benchmarks/word-chiplets/rlp-header-replay/access-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/header-access-list-reproduction \
  --mode proof
```

The exact from-Git gate rebuilt all 17 modules, accepted one 157,704-byte proof for the real original envelope plus 37 positive payloads, and rejected 24 actual false proofs. Three false count receipts recompute all locally valid fee/public outputs; the parsing receipt still rejects. The independent reference checks canonical RLP children; fixed-width byte payloads are never treated as integers. [Replay wrapper](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/benchmarks/word-chiplets/rlp-header-replay/access-run.py#L40-L107), [reference parser](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/benchmarks/word-chiplets/rlp-header-replay/make-access-fixtures.py#L13-L79).

The real payload is `[114,897)`, with five entries and twenty key occurrences. Its parser starts at clock 120 and returns 161; data counting uses reads 162–164 and completion 165. Intrinsic gas remains 71,920. The 17-word public result contract is unchanged, and both independent access-count logical arguments are removed. Warm-set population from the actual values, signature validation, authenticated context/state, affordability/prepayment, root launch and settlement remain separate. The original Shanghai fixture is unchanged; no timing or full transaction-validity claim is made.


## Complete gas × price integer multiplication

The pure callable takes 32-bit gas plus four full price limbs and returns all five product limbs, including the high bits above 255. It uses one generic radix-2²¹ body with 26 Narrow21 products, 25 checked additions and exact digit/carry slices. No state or prepayment is performed. [Source](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L15-L119).

```
python3 benchmarks/word-chiplets/rlp-header-replay/gas-product-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/gas-price-product-reproduction \
  --mode proof
```

The from-Git replay rebuilt all 18 dependencies and preserved all 42 earlier export records. One 166,576-byte complete proof covers 362 independent integer-oracle products; eight generated false proofs reject, including dropping a nonzero fifth limb. Actual geometry is 108 named/physical primary words and 365 arithmetic image words. Raw frames are saved for future same-witness backend comparisons; all six retained source/fixture/frame/boundary/proof/report files reproduce byte-for-byte. No backend build, timing or transaction-admission claim is included.


## Pure fee affordability and gas-only debit

The new arithmetic callable binds two full five-limb product receipts, checks effective price ≤ maximum, and compares the complete maximum gas cost + message value against balance padded with a zero high limb. It explicitly checks the paid high limb zero before subtracting only the effective gas charge. Its 17 logical inputs and 9 outputs contain no account/admission authority. [Source and exact constraints](https://github.com/morgana-gpt/zoltraak/blob/7f79f3ff404808573e4d4759ba3f511be3999bf1/ZoltraakEVM/ZkEvm/WordDsl/FeeAffordability.lean#L14-L64).

```
python3 benchmarks/word-chiplets/rlp-header-replay/affordability-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/fee-affordability-reproduction \
  --mode proof
```

The exact from-Git replay rebuilt 19 modules, preserved all 43 older exports, accepted one 184,016-byte proof for 328 funded bigint cases and rejected 14 generated false proofs. Four product forgeries recompute every local equation/public output; only the actual product receipts reject. The consumer has 49 physical words and 105 arithmetic image words. Including both product visits gives 265 physical / 835 arithmetic image words per invocation, excluding callable/resource transport and declarations. Raw frames, boundary and all six retained artifacts reproduce byte-for-byte. Header/account binding and actual state prepayment remain separate.


## Actual header fields with conditional funded balance

The strongest coordinator extends the existing header source directly: it passes the actual private gas limit, maximum fee, value and checked effective price to the arithmetic consumer without decoding them again. Only conditional balance4 is added to the old 14 logical arguments; paid charge5 and remaining balance4 are appended to the old 17 results. The older source remains unchanged. [Coordinator](https://github.com/morgana-gpt/zoltraak/blob/2b8980c179b64bbabf3f3d39427f78ec76bc1021/ZoltraakEVM/ZkEvm/WordDsl/Type2FundedHeader.lean#L16-L37).

```
python3 benchmarks/word-chiplets/rlp-header-replay/funded-run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/funded-header-reproduction \
  --mode proof
```

The 90-word coordinator exports as body 45, preserving all older 44 records. One 169,896-byte proof accepts five actual-byte cases; ten false proofs reject, including six all-local-valid product/price/balance receipt forgeries. The from-Git replay rebuilds 20 modules and reproduces all seven retained files byte-for-byte, including raw physical frames and the public boundary. Original signed bytes and original clock behavior remain exact. Synthetic high-price/value variants retain signature fields without re-signing and are explicitly signature-unchecked. A consistently changed public balance is a valid different conditional statement; forged child balance with the public context fixed rejects. Account authentication/state debit, signature validation and admission authority remain separate.
