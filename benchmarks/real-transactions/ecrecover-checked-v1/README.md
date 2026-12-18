# Checked guarded source and conditional ECRECOVER fragments

The source/local/outer gate passed. All 897 original component IDs and logical
ports are preserved; complete compiled equation/port certificates check their
coordinate correspondence. The 42 Rust-tail components remain byte-exact.
Both actual native byte pairs from transactions 16 and 22 passed conditional
local fragment checks and the public-mode deterministic recovery checker.
No complete message or block IOP proof ran.

| Source geometry | Original 897 | Guarded same 897 | New worker |
|---|---:|---:|---:|
| Boolean rows | 931,121 | 952,834 | 733 |
| Witness words | 41,072 | 41,410 | 41 |
| Boolean affine variable terms | 4,907,995 | 4,998,344 | 3,041 |
| Boolean nonzero constants | 487,897 | 504,415 | 417 |
| Tuple words | 98,254 | 98,254 | 160 |

Guards add 21,713 rows (2.332%) and 338 words. Including worker ID 897, the new
898-source directory totals 953,567 rows and 41,451 words. These are compiled
source costs, not active workload costs or prover timings. The coefficient
counts cover Boolean ABC matrices; they are not full transport nonzeros.

The complete original-row multiset and every original port bit expression are
checked under a monotone injective word map preserving bit offsets. Candidate
search never supplies acceptance authority: the [independent verifier](https://github.com/morgana-gpt/zoltraak/blob/5c4f5de1e1157ca16c5dccb228b3852276418925/benchmarks/real-transactions/ecrecover_wire_map.rs#L99-L113)
must accept the full certificate. The accepted run has 712 byte-exact
components, 144 verified identity candidates and 41 verified nonidentity maps.
No recursive search or vacuous/unsatisfiable case was used. Additional paired
kernel controls cover two synthetic argument/reply patterns for every original
Lean body (1,710 total). They are functional tuple checks, not accepted EVM
executions.

The two fragments use actual 128-byte inputs and 32-byte outputs but explicitly
chosen owners/clocks: run 18,884,864, children 1,016/1,022 and start clocks
100/200. They do not assert host-to-component witness generation. Six local
gas/clock/padding controls reject. Both deliberately changed output receipts
remain locally valid. The outer checker accepts the two valid public receipts
and rejects the forged array at receipt 0's recovered-address mismatch; receipt
1 of that forged array is not reached. Both valid signatures are low-s.

`summary.json` pins all input/code/runtime hashes and raw artifacts.
`component-costs-and-drift.csv` gives per-component costs, coordinate drift and
certificate hashes. `local-and-source-gate.json`, `native-receipts.json`,
`outer-valid.json` and `outer-forged-output.txt` retain the small gate results.
The 3.96 MB full coordinate certificate and 826 KB per-component compiled-cost
report remain in the external artifact directory, with hashes in the
summary; they are not replaced by the CSV. The old full guard manifests are
already retained separately and are not duplicated here.
Full compiled matrices are reproducible from the fixed inputs/runtime; this
gate retains their per-component hashes and costs rather than matrix copies.
Each CSV coordinate hash uses sorted-key compact JSON of that component's
complete certificate object, with no trailing newline.

Reproduce with the published [driver](https://github.com/morgana-gpt/zoltraak/blob/5c4f5de1e1157ca16c5dccb228b3852276418925/benchmarks/real-transactions/ecrecover_source_gate.rs#L97)
and its sibling `ecrecover_wire_map.rs`, using `rustc --edition=2024 -O -C
target-cpu=native`. Select `rcs`, `serde`, `serde_json`, and `sha2` aliases by
target name from the hash-pinned runtime manifest, with its frozen runtime
directory as `-L dependency=...`. The summary records the exact compilation
command and request paths. Run the binary with `REQUEST_JSON FRESH_OUTPUT`,
then use the existing checker:

```sh
check_native_receipts --input FRESH_OUTPUT/native-receipts.json \
  --run 18884864 --expected-count 2 --output FRESH_VALID_REPORT
check_native_receipts --input FRESH_OUTPUT/forged-output-receipts.json \
  --run 18884864 --expected-count 2 --output FRESH_FORGED_REPORT
```

The first returns 0. The second must return 1 for the exact cryptographic
mismatch recorded here; a parse or count error is not a passing negative.
These are `--input` public-receipt checks, never unbound `--host-input` mode.
Session 33807 and every child exited and were reaped; the native slot was
released. Recorded seconds are single acceptance-gate durations, not prover
performance measurements.

Next obligations remain complete owned CALL/native/frame-return proof binding,
invocation completeness, a high-s positive control, unsupported native outcome
domains and the fixed-profile Shanghai opcode/gas/refund refinement audit.
