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

The expected supported population is 397 ordinary sources and 18 distinguished
LE/BE Keccak sources that this stock adapter rejects. Every rejected source is
listed by name and reason. No Boolean count is assigned to it: those bodies also
contain ordinary glue whose cost is missing from the supported subtotal. This
is not a complete 415-source cost total. The current catalogue has no BigMul
source primitive; that says nothing about completeness of heavy EVM coverage.

For each supported source the extractor reports actual ragged Boolean rows,
native field rows, backend word expansion, and affine term occurrences. A row
is classified as *syntactically nonlinear* exactly when both multiplicands have
variable terms; all other rows are reported separately. This is not Boolean
algebra simplification: repeated variables can make a syntactically quadratic
equation linear as a function on Boolean inputs. Native term counts describe
the actual legacy bit-prefix reconstruction, not an imagined native-only map.
Per-component next powers of two are a separate logical-domain reference;
they are not the initially stored ragged ABC row count.

For a chosen cold-once active set S, the first 64-lane Boolean-pack count is
Σᵢ∈S rᵢ, with rᵢ the actual row count. It is neither 64·Σrᵢ nor the sum of
logical powers of two. One live invocation can activate at most one lane per
row. The all-zero prepared-pack measurement is not an upper bound: production
Rs64 filters completely zero ABC rows before its message/fold kernels. A
nonzero one-live-lane control is needed for an educated row contribution.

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

Current Source records do not declare an unused-helper review classification.
Zero call indegree does not establish unreachability: public callable roots,
resource clients and opcode handlers need not have an ordinary incoming call.
An all-definitions-once inventory is therefore a static hypothetical, not a
claim that one valid EVM execution visits every conformation. Zero-visit
components contribute no evaluated local rows but can still determine public
global dimensions or matrix-evaluation work while present in the key.

No runtime implementation or source schema is changed by this extraction.
