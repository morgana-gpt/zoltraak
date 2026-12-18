# Candidate public bytes for historical block 18,884,864

Prepared all 30 transactions' candidate root outputs and 123 ordered log
preimages, using only `index`, transaction hash, `logs` and `output` from the
pinned host files. Data comprise 8,160 log-data bytes and 1,664 output bytes.
No host status, gas, receipt, state delta or EVM trace drives acceptance.
The format is the exact schema consumed by `outer_public_bytes.py`:
`{schema_version: 1, transactions: [{index, transaction_hash, logs, output}]}`.
[Canonical consumer](https://github.com/morgana-gpt/zoltraak/blob/a6020375cf711ef170e7a23d47b31f2cb04bf2d3/benchmarks/real-transactions/outer_public_bytes.py#L47-L91),
[candidate extraction](https://github.com/morgana-gpt/zoltraak/blob/286c1676518b475b534dccfd871eca596e38d7d4/benchmarks/real-transactions/extract_public_byte_preimages.py#L131-L153).

The raw candidate file stays outside Git:

```
/home/codex/work/evm-message-proof-artifacts/block-path/all30-public-byte-preimages-v2/byte-preimages.json
SHA256 ce53f16a91fc35bf315b8466255b9dc6b94445624974079524f97ad4d11a1505
72,063 bytes
```

The artifact directory also contains `manifest.json`, the running-WG manifest
snapshot and `claim-hash-matches.json`. Their exact paths/hashes and the compact
transaction inventory are in `summary.json`; no log/output payload is vendored.
Manifest SHA256 is
`3eac4681380651f7f2a2931dd860c0961ccb7c37014bc4149b2d726c95a7e2a4`.
Hash-match report SHA256 is
`901dbd1444e5bff19ed7f349cbd9102045ad22a73bf4c28670d1a1e586969fe4`.

For transactions 0–19, all candidate output lengths/hashes and ordered log
indices, addresses, topics, data lengths/hashes match the actual SHA-pinned
`message-witness.json` claims. This covers 81 logs. These are byte-field
matches, not proof verification. The snapshot happened to contain completed
entries 0–21, but this task intentionally checked only 0–19. Transactions
20–29 remain unchecked here. Candidate objects for transactions 0 and 1 also
equal the earlier prefix sample exactly.
[Byte-only comparison](https://github.com/morgana-gpt/zoltraak/blob/286c1676518b475b534dccfd871eca596e38d7d4/benchmarks/real-transactions/extract_public_byte_preimages.py#L60-L91),
[actual witness input and explicit comparison range](https://github.com/morgana-gpt/zoltraak/blob/286c1676518b475b534dccfd871eca596e38d7d4/benchmarks/real-transactions/extract_public_byte_preimages.py#L155-L174).

Reproduce with the published source, a fresh HDD output path and the retained
snapshot as `--claims-manifest` if the live manifest has since changed:

```bash
python3 benchmarks/real-transactions/extract_public_byte_preimages.py \
  --bundle /home/codex/work/evm-message-proof-artifacts/real-transactions/pinned-v1/extracted/rsp-mainnet-18884864.json \
  --host-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-replay-v2 \
  --claims-manifest /home/codex/work/evm-message-proof-artifacts/block-path/all30-public-byte-preimages-v2/claim-manifest-snapshot.json \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/all30-public-byte-preimages-reproduced \
  --source-commit 286c1676518b475b534dccfd871eca596e38d7d4
```

The extractor pins the bundle, all 30 host-file hashes and existing byte/hash
helpers before importing them. It hashes source/worker/runtime manifests as
provenance metadata, loads no native libraries, starts no child processes and
caps its own address space at 4 GiB. Python data session 85973 exited zero and
was reaped. The first attempt 13916 stopped because a retained producer lacked
an unnecessary second `claim.json` export; the corrected source reads the
actual typed witness's claim directly. Its failed v1 snapshot was preserved,
and no byte/hash assertion was weakened.

Final use must bind **all 30** candidates to the exact typed claims reconstructed
by the actual final proof verifier, then check canonical receipts/bloom and
cumulative gas from independently derived accounting. Forward MPT prepayment,
fees, transaction signatures, public native-receipt recovery, withdrawals and
header/fork obligations remain mandatory. Prefix consumers require an exactly
matching prefix candidate list; they must not silently ignore extra entries.
This preparation is historical Shanghai data only, not Osaka validation,
occupancy evidence or full-block acceptance.
