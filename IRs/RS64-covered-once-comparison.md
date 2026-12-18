# Matched covered word-DSL catalogue once: source contract

This is a new matched producer-cost comparison, separate from the completed original 897-definition preword experiment. It uses the exact same canonical 415-slot word-DSL input on the old stock mixed-Rs64 backend and the latest repeated-block word-chiplet backend. The old compiler supports 397 ordinary bodies and does not support 18 LE/BE Keccak bodies. Coverage is therefore **397 ordinary bodies once, including all 33 ordinary no-caller helpers, plus 18 inactive interfaces at count zero**. This is not a full-415 or cryptographic-cost result.

The preparer pins the original catalogue SHA256 `9f706f85cdbbb9281ca1eb1ab7007d1d9725451318582121b86308572e117bb5` and the source-word/coverage inventory from `c67c0abe40026a778d02544411d13f06281e5b55`. All 397 active source objects remain identical under canonical serialization. Only the 18 unsupported declarations become explicit interface-only stubs, identically on both sides. Names/order remain unchanged; callable aliases and argument/result arities remain exact. Stub arguments and results use separate declared inputs; a noncallable empty stub has one unused backing input because the old RCS representation rejects zero-width declarations. Stubs have no operation, assertion, resource, call or actual frame. There is no private-boundary producer invented to close their missing calls.

Two common raw physical source-frame files cover zero and deterministic dense words. Both have 415 slots; every covered body has exactly one frame, and every inactive interface has an empty frame list. The data is not generated with semantic admission checks. Source word 0 of `shared_fault` at slot 79 supplies fresh commitments between salts; this body has no arithmetic chiplet or old local equations, while its real resource ports stay present.

Before any timed sample, the paired controller must compare the two compilers' index-order metadata exactly: source JSON, physical widths, named/unnamed word layout and roles, auxiliary kinds, chiplet signature/affine ports, images/matrix/builtin IDs, and actual source send/receive projections. Both use an empty typed public boundary. No host inputs or independent products are supplied to make the source equations pass.

The old path uses frozen `e32ca14e25309771142a339d761e86fd2f50236a` and `StockMixedProgram`. Its genuine CodeByte/Narrow backend auxiliaries and required appended legacy-entry word are recorded separately. Every projected frame is restored to check exact equality with the shared source frame. Projection is timed separately; the total from source frames includes it, while backend pack/prove is also reported separately.

The latest path uses frozen `376a3ce902e8df2a223516717d11df25ca85b7fc`: the canonical resource/call linker and `WordProgram.with_repeated_blocks()`. Its complete producer includes commitment, all active chiplet families, actual permutation checks, transpose/contraction and final PCS. Neither backend is rebuilt.

These once-each zero/dense frames deliberately need not satisfy the source equations or form an EVM execution. Producers must complete and their verifiers must reject. Rejection latency is not valid-proof verification performance. A separately traced same-salt diagnostic must have exactly the complete proof bytes of its untraced counterpart. All trace-root sums use only singleton paths, with residual and inclusive-minus-commitment/PCS boundaries kept explicit. Latest built-in phase profiles and old traced budgets are not interchangeable repetitions.

The first gate is one zero-pattern full producer per backend plus its separate exact traced replay. If approved afterward, the bounded pilot uses one warmup plus four measured contexts per pattern/backend, with alternating paired order and only one producer active at a time. Both children remain attached, are terminated/reaped on interruption, and use four native workers plus four Rayon workers under a 24 GiB per-child address-space cap. No parameter grid or measured result is included in this initial checkpoint.

The shared controller source is `benchmarks/word-chiplets/covered_once_run.py`. It compiles only the two small drivers against the hash-checked frozen manifests, keeps both children attached, and checks the complete description arrays before sending any sample. A sample command carries pattern/salt/warmup/trace flags; both children independently hash the identical mutated source frames. Only one child receives a proof command at a time. The controller verifies same-source hashes across the pair and same-proof hashes across traced/untraced calls, then explicitly exits and reaps both children. A shape/error/metadata mismatch aborts the gate and terminates all remaining children. The repeated setup's arithmetic image-word count excludes permutation projections; the full proving profile includes them.

```sh
python3 benchmarks/word-chiplets/covered_once_run.py \
  --catalogue /path/to/catalogue-integration-415-v1/catalogue.json \
  --old-runtime-manifest /path/to/single-local-narrow-v1/runtime-manifest.json \
  --new-runtime-manifest /path/to/column-groups-v1/runtime-manifest.json \
  --mode smoke --output /fresh/artifact/path
```
