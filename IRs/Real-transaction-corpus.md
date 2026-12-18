# Pinned real transaction corpus

The corpus work is isolated on `experimental-real-transaction-corpus`. Existing local call, storage and loop fixtures were synthetic. This pass imports original public transactions and their recorded context without changing signatures, gas limits or fork rules. Extraction checks pass for 33 original signed envelopes and the included parent bytecode hashes. The original fourteen-op message now passes two complete execution-fragment proofs, with the admission boundary described below. No gas-per-second measurement is claimed.

The first committed vector is transaction 1 of Scroll-mainnet block 5,224,657. It retains the exact signed legacy envelope, all fourteen recorded opcode steps, calldata, code, per-transaction state/storage material, expected output and original gas fields. Its transaction hash and target bytecode hash were recomputed. Sender recovery and state-proof authentication are not claimed. The MIT copyright notice is retained.

The source is a real trace fixture in Scroll's zkEVM repository. An ignored conversion test explicitly loads the file, and the repository separately contains MockProver block/transaction workflows. This does not establish that an independently verified cryptographic proof of this exact block was fetched or checked.

## Original envelope and Osaka incompatibility

The unchanged signed transaction has nonce 19, gas price 420,000,000, gas limit 21,116, value zero and calldata `0x632a9a52` on chain 534352. Its four nonzero calldata bytes require an EIP-7623 floor reservation of 21,160. Thus this envelope is invalid under Osaka admission. Its original 52 execution gas and 21,116 recorded transaction gas must not be reused as an Osaka receipt or gas-per-second claim. The source header's base fee is null, and the extractor does not replace it with zero.

The recorded Scroll version is `5.3.9-mainnet-c430a6cf`. Scroll's ZkTrie/Poseidon state commitments and L1 data fee differ from Ethereum's account/state and transaction-fee protocol. The deprecated sender snapshot and `prestate` balance also belong to distinct stages: their difference equals the full gas-limit purchase plus L1 fee. Both are retained without silently choosing a transaction-admission balance.

## Extracted Ethereum-mainnet block

A bounded, pinned RSP RPC cache contains Ethereum-mainnet block 18,884,864: thirty transactions and recorded block gas 4,266,500. The extracted 5.36 MB bundle retains the full original block/parent context, signed envelopes, 113 unique parent accounts, 372 storage slots, 67 code-hash entries including empty code, and expected post-state proof material. All thirty envelope hashes and all included parent code hashes were recomputed. Types are one legacy, one EIP-2930 and twenty-eight EIP-1559 transactions. The cache supplies neither individual receipts nor execution traces, and the extractor does not invent them. State-trie proofs and sender recovery are retained as unverified obligations.

The index-zero header vector is also committed: its sender parent nonce is the actual transaction nonce 20,207, so that state applies directly without a prior prefix. The exact EIP-1559 envelope, five-address/twenty-slot access list, base fee and parent account proof are retained for the separately scoped header-arithmetic proof. This does not establish decoded-envelope/signature/MPT/account/prepayment validity.

The source archive is 37,392,218 bytes, below the explicit 40 MiB fetch cap; it is retained outside Git. This is an RSP input fixture, not an independently verified published proof. Its original Shanghai profile must remain distinct from Osaka. The RSP code has MIT/Apache licenses; no license is inferred for the separate `rsp-tests` repository, whose pinned tree has no license file.

The intended inventory distinguishes gas limit, recorded transaction/receipt gas where supplied, execution gas and unavailable measurements. Transactions after index zero require their real preceding block prefix or a genuine per-transaction snapshot. An available opcode-family name does not imply support for every call/native/state/admission domain. Root header admission remains separate work.

## Representative recorded workloads

| Source | Trace steps | Recorded transaction gas | Recorded root execution gas | SLOAD / SSTORE / SHA3 visits | Missing successful families in canonical379 |
| --- | ---: | ---: | ---: | --- | --- |
| Scroll swap, index 0 | 8,101 | 127,123 | 104,515 | 22 / 10 / 21 | MUL, DIV, SDIV, MOD, SMOD, MULMOD, EXP, LOG3 |
| Scroll tiny contract, index 1 | 14 | 21,116 | 52 | 0 / 0 / 0 | None at the opcode-family level |
| Scroll approval, index 2 | 332 | 59,854 | 38,246 | 5 / 1 / 4 | DIV, LOG3 |
| RSP mainnet, all 30 transactions | Not supplied | Only aggregate block gas supplied | Not supplied | Not supplied | Unknown without execution/trace |

The Scroll swap has seven internal call frames and the approval one; the tiny contract has none. No call tree targets an address in our selected native registry. These are actual trace counts, not estimates from bytecode. Opcode operand stack/memory snapshots are absent, so host witness generation still needs to execute the original code. Named-family availability does not establish all gas, native, transfer, rollback or state/admission domains. The inventory retains every extracted transaction, including unsupported cases.

The initial candidate search also checked RSP's older `reth-1.2.0` README recommendation of block 20,526,624. That block is not in the pinned current public cache, so it was not silently substituted or fetched through a private RPC. The available thirty-transaction mainnet block is explicitly identified instead.

Provenance and hashes are recorded in `benchmarks/real-transactions/manifest.json`. The extractor code rejects unsupported envelope types rather than normalizing them. Witness-generation, prover and verifier observations are reported separately.

## First actual message execution proof

The original tiny Scroll message executes all fourteen recorded operations through existing canonical Word DSL bodies, with its exact 74-byte code object and four-byte calldata. A separate scalar interpreter checks every recorded PC, opcode, depth, gas-before and gas-cost. Source resource reads come from one strict namespace/owner/key/timestamp/value ledger; the full source/provider boundary cancels exactly. The real memory-growth implementation binds the MSTORE receipt `[43, 0, 64, 0, 0, 0, 32, 0, 0, 0] → [34, 3]`. The execution ends with selector `0x632a9a52`, remaining gas zero, paid extent three and RAM cell two equal to 128. See the [actual trace construction](https://github.com/morgana-gpt/zoltraak/blob/37058ba099fb6fc0d79f13fa9b680a11450e2689/benchmarks/real-transactions/tiny-replay/trace.rs#L104-L267).

Both complete proofs pass against frozen T2 source 99ec1fc18c860e350a992952f55d17d413d8bca1. The first proof is 121,408 bytes and closes scratch cells with sparse zero providers and calldata with the typed namespace-2 provider. The second proof is 121,208 bytes and instead fixes exact public initial/final stack and RAM tuples; the genuine memory helper and typed calldata provider remain connected. The [two boundary constructions](https://github.com/morgana-gpt/zoltraak/blob/37058ba099fb6fc0d79f13fa9b680a11450e2689/benchmarks/real-transactions/tiny-replay/trace.rs#L270-L316) distinguish private provider final values from a public final-state claim.

Six freshly generated false proofs reject: altered expansion gas, altered SHR result, altered admitted calldata, altered public final selector, altered public RAM value and the missing memory-helper implementation. The [complete proving and rejection gate](https://github.com/morgana-gpt/zoltraak/blob/37058ba099fb6fc0d79f13fa9b680a11450e2689/benchmarks/real-transactions/tiny-replay/replay.rs#L44-L73) keeps the original 52 execution gas separate from recorded transaction gas 21,116. The source runtime, canonical379 export, original vector and generated artifact hashes are retained in the gate record.

This is an execution fragment of the unchanged original message. The signed envelope remains invalid under Osaka. The proof does not establish sender recovery, envelope admission, root-frame launch, account/state/code-root authentication, a receipt, Scroll's L1 fee, settlement, block validity or equivalence between fork profiles. Code and initialized calldata-descriptor histories are explicit public boundaries. Initial scratch zeroing and exact calldata facts are owned through the actual providers. These correctness-gate timings are not a throughput benchmark. The approval, swap and untraced mainnet transactions retain their listed replay gaps.
