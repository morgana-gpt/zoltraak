# Pinned real transactions

The inventory is unfiltered: 30 Ethereum-mainnet transactions from RSP's public RPC cache and all 3 transactions from Scroll's public trace fixture. The bounded extractor reconstructs every signed envelope, checks each transaction hash, merges consistent same-parent account/storage proofs and checks every included parent bytecode hash. The extractor does not run an EVM, recover sender signatures, authenticate state proofs, or generate a workload proof. A separate bounded replay now proves the tiny original message's fourteen operations against the canonical Word DSL; its admission limits are explicit below.

```
python3 benchmarks/real-transactions/extract.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/real-transactions/pinned-v1 \
  --catalogue /home/codex/work/evm-message-proof-artifacts/word-chiplets/catalogue-integration-379-v1/catalogue.json
```

Both upstream downloads are pinned by full Git commit, exact size and SHA256, with 4 MiB and 40 MiB caps. The extractor writes generated source/witness bundles outside the checkout. It never starts Redis or executes upstream scripts. The Redis reader supports only the pinned string/metadata format and rejects unknown object encodings. The RDB's upstream SHA256 is checked; its Redis CRC is not independently recomputed.

RSP mainnet block 18,884,864 is a 30-transaction Shanghai block. Its 5.36 MB extracted bundle retains the original full block, parent header, signed envelopes, 113 unique parent accounts, 372 storage slots, 67 matching code blobs and expected post-state proof material. Its cache does not contain individual receipts or execution traces. Transactions after index zero require the exact preceding transaction prefix; parent state is not their individual prestate. The full archive remains outside Git; no license is inferred for the separate `rsp-tests` data repository.

The committed mainnet index-zero header vector retains the exact original bytes and parent-account proof. Its raw parsed fields are suitable for the separately scoped public header-arithmetic call, while signature/MPT/account/prepayment claims remain unproved.

The committed Scroll vectors retain the original header/fork, signed gas limits, calldata, code/state and recorded traces. The tiny 14-op transaction is an Osaka calldata-floor negative: gas limit 21,116 is below floor 21,160. Its 52 execution gas is separate from its recorded 21,116 transaction gas. The approval has 332 actual steps but requires missing successful DIV/LOG3 families. The swap has 8,101 steps and additional missing heavy arithmetic families. Its complete input is reproducibly extracted to the artifact directory rather than duplicated in Git. Scroll's MIT notice is retained. Scroll's L1 fee and ZkTrie/Poseidon commitments are not Ethereum Osaka state/fee semantics.

`inventory.csv` leaves unavailable quantities blank. `TRACE_NOT_AVAILABLE` never means zero operations. The opcode list is a successful-family availability inventory against canonical379; CALL domains, native execution, state/receipt authentication, transaction launch/admission, settlement and host witness generation remain additional blockers. No coverage percentage or gas/s is claimed.

The [tiny-message replay](https://github.com/morgana-gpt/zoltraak/blob/37058ba099fb6fc0d79f13fa9b680a11450e2689/benchmarks/real-transactions/tiny-replay/README.md#L1-L30) passes two complete proofs for the unchanged 52-gas execution fragment, with actual memory growth, typed calldata admission and scratch resource ownership. Six generated false proofs reject. A second statement binds exact public final stack/RAM values. Its original signed envelope is still Osaka-invalid; account/code/root-frame admission, receipt and transaction/block validity remain outside both statements. The retained gate report lists exact source/runtime/fixture hashes. The other corpus workloads remain unsupported or unexecuted as documented.

Evidence is deliberately limited: these are project fixtures/input caches and documented execution/proving pipelines. The exact Scroll file is used by an ignored conversion test; RSP's mainnet fixture is used in its client execution test. No independently verified published proof of either exact block was fetched or checked. All provenance, license status, source hashes and resulting file hashes are in `manifest.json`.
