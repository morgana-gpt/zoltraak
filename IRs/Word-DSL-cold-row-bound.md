# Static Boolean-row population for a cold-once estimate

The denominator must match the compiler used by the measured common layer.
The prepared extractor uses the preserved stock mixed-Rs64 adapter compiled at
`e32ca14e25309771142a339d761e86fd2f50236a` on the exact checked 415-source word
catalogue. It does not substitute the historical 897 or 922 source populations.
It performs static lowering only: no witness, proof or benchmark.

The input catalogue SHA256 is
`9f706f85cdbbb9281ca1eb1ab7007d1d9725451318582121b86308572e117bb5`.
The frozen runtime-manifest SHA256 is
`8b5ae6d81969bd19534be4c57d969a2527bf86ea93f9aace190af27b6df1e85e`.
The runner checks every actual library hash and compiles only the extractor.
Run it after acquiring the serialized native window:

```sh
python3 benchmarks/word-chiplets/cold-row-inventory-run.py /ABSOLUTE/NEW/OUTPUT
```

The extracted supported population is 397 ordinary sources and 18 distinguished
LE/BE Keccak sources that this stock adapter rejects. Every rejected source is
listed by name and reason. No Boolean count is assigned to it: those bodies also
contain ordinary glue whose cost is missing from the supported subtotal. This
is not a complete 415-source cost total. The current catalogue has no BigMul
source primitive; that says nothing about completeness of heavy EVM coverage.

The static extraction passed against all 92 hash-checked libraries. Source
checkpoint `241f98d1fc79f869087a5c9fdaeb0b59121c0686` was compiled and run once;
foreground session 14881 exited successfully and all children were reaped. No
backend build or proof was run. The complete per-source records are preserved
in `cold-row-inventory-415.json` and the corresponding CSV; unsupported CSV
counts are blank, not zero.

| Supported 397-source subtotal | Count |
|---|---:|
| Actual ragged Boolean rows | 726,544 |
| Syntactically nonlinear Boolean rows | 490,093 |
| Other Boolean rows | 236,451 |
| Boolean affine terms | 7,590,905 |
| Native field rows | 4,884 |
| Syntactically nonlinear native rows | 3,921 |
| Other native rows | 963 |
| Native affine terms in actual legacy bit view | 789,267 |
| Sum of per-source next-power-of-two Boolean references | 1,010,336 |

There are 338 supported sources with native rows and 12 supported sources with
zero Boolean rows. The unsupported set is the LE `keccak_f1600` source and 17
BE full/tail sponge sources, explicitly named in the JSON and CSV. No helper
reachability classification or visit population is inferred by this extraction.

For each supported source the extractor reports actual ragged Boolean rows,
native field rows, backend word expansion, and affine term occurrences. A row
is classified as *syntactically nonlinear* exactly when both multiplicands have
variable terms; all other rows are reported separately. This is not Boolean
algebra simplification: repeated variables can make a syntactically quadratic
equation linear as a function on Boolean inputs. Native term counts describe
the actual legacy bit-prefix reconstruction, not an imagined native-only map.
Per-component next powers of two are a separate logical-domain reference;
they are not the initially stored ragged ABC row count.

For a chosen cold-once active set S, the allocated first 64-lane pack count is
Σᵢ∈S rᵢ, with rᵢ the actual row count. It is neither 64·Σrᵢ nor the sum of
logical powers of two. One live invocation can activate at most one lane per
row. The all-zero prepared-pack measurement is not an upper bound: production
Rs64 filters completely zero ABC rows before its message/fold kernels. A
nonzero one-live-lane control is needed for an educated row contribution.
For general visit counts nᵢ the nominal allocated count is
Σᵢ rᵢ·ceil(nᵢ/64), with zero visits contributing zero. Actual kept packs depend
on evaluated ABC values and are not determined by this static row count or by
the syntactic nonlinear/other classification.

Do not multiply the full common-layer intercept by the number of components.
Shared challenges, global axes, normalization, permutation and commitment work
are paid at their actual joint boundary. Affine evaluation depends on term
counts and is outside a prepared-ABC kernel measurement. Native field rows need
their own calibration; arbitrary extension-field residuals cannot use fixed
Boolean batching weights. Distinguished accelerators require separate costs.
The row inventory alone is not a proved wall-time upper bound.

The historical full 897-ID CSV has 945,343 actual Boolean rows; its review-only
828-ID subset has 908,877. The separate 922-source/935-proof-component snapshot
has 1,047,052. These are different retained programmes. Display aliases must be
deduplicated by physical ID, and the old 69 unused-helper labels cannot be
transferred to the current 415 sources. Exact historical hashes and sums are
retained in `cold-row-inventory-context.json` for context only.

The [migration inventory](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/IRs/Experimental-word-DSL-migration.md#L49)
identifies 34 current catalogue bodies with no authored callers. Their exact
names match this 415-source JSON: `frame_gas_admit`, 16 `copy_tail` conformations,
16 `copy_fragment` conformations and the unsupported legacy LE Keccak helper.
The report-only summary script also checks that their callable names have no
incoming ordinary calls in this exact JSON. It does not infer the same
classification for resource-driven sources.

| Documented ordinary population | Bodies | Ragged Boolean rows | Native rows |
|---|---:|---:|---:|
| `frame_gas_admit` without an authored caller | 1 | 32 | 0 |
| Standalone pure copy bodies without authored callers | 32 | 70,624 | 560 |
| Supported subtotal excluding those 33 bodies | 364 | 655,888 | 4,324 |

The excluded ordinary subtotal is 70,656 Boolean rows: 41,328 syntactically
nonlinear and 29,328 other. The remaining 364 ordinary bodies contain 448,765
syntactically nonlinear and 207,123 other Boolean rows. All 34 names and the
32 copy-body costs are itemized in `cold-row-inventory-populations.json`.
Exclusion changes a reporting population, not the compiled program. Standalone
public helper calls are still possible, and the remaining 364 bodies are not
asserted to be reachable together in an EVM execution.

Current Source records do not declare an unused-helper review classification.
Zero call indegree does not establish unreachability: public callable roots,
resource clients and opcode handlers need not have an ordinary incoming call.
An all-definitions-once inventory is therefore a static hypothetical, not a
claim that one valid EVM execution visits every conformation. Zero-visit
components contribute no evaluated local rows but can still determine public
global dimensions or matrix-evaluation work while present in the key.

The ragged row sum describes the initial local-row population. It does not
establish the storage geometry or work of subsequent shared row folding; any
global row-axis materialization and fixed intercept require separate source
inspection or a measured common-layer boundary.

No runtime implementation or source schema is changed by this extraction.
