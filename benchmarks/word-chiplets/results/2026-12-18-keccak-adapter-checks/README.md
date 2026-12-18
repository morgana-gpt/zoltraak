# Specialized Keccak-f word adapter: complete authentication checks

The 75-port Keccak-f adapter is executable with the pinned specialized donor GKR and the existing global word commitment/transport. Its relation is M = round0..11(I), O = round12..23(M), with 25 words each for input, midpoint and output. It adds no Keccak circuit, separate commitment or donor PCS call. This is Keccak-f[1600]; sponge absorption, message padding and the EVM SHA3 opcode remain separate layers.

The shared Rust release build passes, including the native midpoint helper and new DSL/schema source. The specialized bounded checks pass:

- 18 complete authenticated proofs, across N = 0, 1, 3, 511, 512, 513, including dense, factored, staged and native-bypass closings.
- Seven actual generated false proofs with changed input, midpoint or output advice reject, as do 66 malformed/trailing controls.
- Two cases include actual paired-E finite-multiset receipts with public input/output boundaries; no external witness producer is assumed.
- Six actual old-program permutation-side-id-17 streams are byte-identical to the frozen pre-Keccak runtime, using both original staged and native-bypass keys. Each runtime rejects six trailing controls.
- All 20 short plus four retained large old staged streams and two legacy dense/factored streams remain byte-identical; their 84 malformed/false controls pass.
- The specialized count ceiling rejects before cache allocation. A constructor-only guard confirms that no-Keccak permutation-side-id-17 programs retain the larger generic count ceiling.

All new live Keccak claims remain whole in the frontier under native bypass: they contain 75 ordinary and 50 additive terms on the original 75 ports, with explicit repeated port indices. Separate permutation families can still bypass normally. Final lanes and donor endpoints are fixed before Phi and the 27 independent local batching weights.

The donor uses depth 12 and at least 512 instances. Global port padding stays zero, while donor padding is the true zero-input Keccak trace. The adapter explicitly subtracts the known final-output and midpoint contributions, including the 64 raw slice corrections before applying Phi. Spare slots 50..63 stay literal zero. N = 1 exercises high zero-address selectors absent from the global live cube; N = 513 exercises a partially live second 512-instance block.

The original instance-point grind, every donor layer grind and the existing ring-map grind are retained. The existing 125-bit round-by-round target is not replaced by a smaller challenge field. No O(N) hint is introduced. The verifier still traverses the public layout/matrix plans; the fixed local interface alone is not a logarithmic-verifier claim for arbitrary programs.

The first implementation has an explicit experimental per-local-batch ceiling of 2^20 live permutations, reflecting the donor cache cost. The logical table costs 512D bytes and cached rounds about 5,000D bytes before scratch/global transport, for D = max(512,next_power_of_two(N)). This does not lower the generic word-registry limit and does not establish full-EVM capacity coverage. Public chunking of larger Keccak families, with fixed high address selectors and the same W commitment, remains outstanding.

Implementation: [specialized local adapter](https://github.com/morgana-gpt/zoltraak/blob/92b6ae46b7bc356dde2ec117c0b356427a5cfe5e/src/word_chiplets/keccak.rs#L172-L379), [native midpoint helper](https://github.com/morgana-gpt/zoltraak/blob/435a7c7c5931f8ebd51ff3865d4ea0d097b51eb6/src/word_chiplets/keccak_state.rs#L9-L50), [target equations and transcript](https://github.com/morgana-gpt/zoltraak/blob/c574be902e774c8099677d5d769351aef3353ad8/docs/word-chiplets-keccak-adapter.md#L17-L39). The native helper separately passed the root's 1,858-state reference/midpoint checks. Lean export and native DSL replay are root-owned follow-up validation; the checks here manually construct the exact 75-port relation and test its complete protocol.

`manifest.json` retains compiler/run commands, proof hashes and process RSS. `runtime-manifest.json` binds exact frozen libraries; `specialized-profiles.json` contains diagnostic spans only, not warmed medians. Frozen compiled source is `662f894f4f5d15e6a8b65d6d8451178a6a8e4e67`, including the root DSL/schema leaf. No compiler error or final control failed in this build/check window.

Reproduction, after the standard retained-stream runner freezes the exact Cargo artifacts:

```sh
python3 benchmarks/word-chiplets/keccak_adapter_check_run.py \
  /home/codex/work/evm-message-proof-artifacts/word-chiplets/keccak-adapter-v1
```

No performance improvement or whole-EVM correctness claim follows from these bounded controls.
