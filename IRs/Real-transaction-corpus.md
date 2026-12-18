# Pinned real transaction corpus

The corpus work is isolated on `experimental-real-transaction-corpus`. Existing local call, storage and loop fixtures were synthetic. This pass imports original public transactions and their recorded context without changing signatures, gas limits or fork rules. No corpus workload proof or gas-per-second measurement has been run.

The first committed vector is transaction 1 of Scroll-mainnet block 5,224,657. It retains the exact signed legacy envelope, all fourteen recorded opcode steps, calldata, code, per-transaction state/storage material, expected output and original gas fields. Its transaction hash and target bytecode hash were recomputed. Sender recovery and state-proof authentication are not claimed. The MIT copyright notice is retained.

The source is a real trace fixture in Scroll's zkEVM repository. An ignored conversion test explicitly loads the file, and the repository separately contains MockProver block/transaction workflows. This does not establish that an independently verified cryptographic proof of this exact block was fetched or checked.

## Original envelope and Osaka incompatibility

The unchanged signed transaction has nonce 19, gas price 420,000,000, gas limit 21,116, value zero and calldata `0x632a9a52` on chain 534352. Its four nonzero calldata bytes require an EIP-7623 floor reservation of 21,160. Thus this envelope is invalid under Osaka admission. Its original 52 execution gas and 21,116 recorded transaction gas must not be reused as an Osaka receipt or gas-per-second claim. The source header's base fee is null, and the extractor does not replace it with zero.

The recorded Scroll version is `5.3.9-mainnet-c430a6cf`. Scroll's ZkTrie/Poseidon state commitments and L1 data fee differ from Ethereum's account/state and transaction-fee protocol. The deprecated sender snapshot and `prestate` balance also belong to distinct stages: their difference equals the full gas-limit purchase plus L1 fee. Both are retained without silently choosing a transaction-admission balance.

## Mainnet candidate in progress

A bounded, pinned RSP RPC cache contains Ethereum-mainnet block 18,884,864: thirty transactions and recorded block gas 4,266,500, plus parent-state account/storage proofs and code responses. The whole candidate archive is 37,392,218 bytes, below the explicit 40 MiB fetch cap; it is retained outside Git. Extraction is in progress. This is an RSP input fixture, not an independently verified published proof. Its original Shanghai profile must remain distinct from Osaka. The RSP code has MIT/Apache licenses; no license is inferred for the separate `rsp-tests` repository, whose pinned tree has no license file.

The intended inventory distinguishes gas limit, recorded transaction/receipt gas where supplied, execution gas and unavailable measurements. Transactions after index zero require their real preceding block prefix or a genuine per-transaction snapshot. An available opcode-family name does not imply support for every call/native/state/admission domain. Root header admission remains separate work.

Provenance and hashes are recorded in `benchmarks/real-transactions/manifest.json`. The extractor code rejects unsupported envelope types rather than normalizing them. All future witness-generation and prover timers will be reported separately, after actual complete workload proofs exist.
