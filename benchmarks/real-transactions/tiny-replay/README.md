# Original 14-op message replay

This driver replays the unchanged code and calldata of Scroll-mainnet block 5,224,657 transaction 1 through sixteen existing canonical Word DSL source bodies. Fourteen opcode visits consume the original 52 execution gas. A real `memory_expand` implementation and its explicit argument/result receipt connect MSTORE to memory growth. The message starts with an empty stack and zero RAM, and ends with selector `0x632a9a52`, paid memory extent 3 and RAM cell 2 equal to 128.

The original signed transaction gas limit is 21,116. Its Osaka calldata floor is 21,160, so this remains an execution-only fragment of an Osaka-invalid signed envelope. The original Scroll profile, transaction bytes, gas limit and header are retained unchanged. No signature, root-frame launch, account/state/code-root authentication, receipt, Scroll L1 fee, transaction settlement, block validity or equivalence between forks is established here.

The replay checks each recorded PC, opcode, depth, gas-before and gas-cost against a separate scalar stack interpreter. Every source history read must match one actual namespace/owner/key/time/value ledger. Generated source tuples must cancel exactly with the public statement and declaration providers. The original trace has no operand snapshots, so the driver does not invent recorded stack or memory values.

Two complete proof statements are constructed:

1. Namespace-2 input words close through the typed immutable-input provider and exact public calldata fact. Sparse zero providers close the two stack cells and one RAM cell. Code and the initialized cold-frame calldata-size/descriptor histories remain explicit public endpoints. Final scratch values are private to this first statement, while the host replay checks them independently.
2. Exact public initial/final stack and RAM tuples replace only the scratch providers. This fixes the final selector, the stale second stack cell containing 224, and the MSTORE result. The typed calldata provider and real memory-growth implementation remain connected.

Six controls generate actual false proofs: forged expansion gas, forged SHR result, changed admitted calldata byte, changed public final selector, changed public RAM value and missing memory-growth implementation. Each verifier must reject. No new source family, source recognizer, native-only predicate or private helper boundary is introduced.

Run from a checkout with the separately frozen runtime and canonical379 export:

```
python3 benchmarks/real-transactions/tiny-replay/run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/integrated-word-runtime-v1/runtime-manifest.json \
  --catalogue /home/codex/work/evm-message-proof-artifacts/word-chiplets/catalogue-integration-379-v1/catalogue.json \
  --output /home/codex/work/evm-message-proof-artifacts/real-transactions/tiny-message-v1 \
  --mode proof
```

The wrapper checks the original vector hash, full catalogue hash and every library hash in the runtime manifest. It selects external libraries by target name, rejects ambiguous selected targets and pins compiled source 99ec1fc18c860e350a992952f55d17d413d8bca1. Source records are selected verbatim from canonical379. Generated fixtures, proofs and binaries stay outside Git. The trace module also returns the source frames and linked boundary for reuse by the alternative backend; it does not implement a second EVM frontend.

Single-run witness/prover/verifier observations are separate fields in the report. They are correctness-gate observations, not a throughput benchmark or gas-per-second result. The 21,116 recorded transaction gas must never be used as an execution denominator for this fragment.
