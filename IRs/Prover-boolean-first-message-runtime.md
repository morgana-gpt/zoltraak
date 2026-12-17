# Original-Boolean first-message runtime comparison

Status: **representative storage comparison pending**. This panel shows lower
prove time at 64 and 512 repeated workloads, with identical proof bytes. Small
controls are slower, and an unchanged source-fold kernel has a different
generated call/frame pattern. This report makes no adoption or general EVM
throughput claim.

## Scope and fixed inputs

The candidate changes the initial original-Boolean cubic message to six packed
residual/difference-plane weight projections. It retains the general path after
binding. Implementation, mathematical conditions and oracle provenance belong
to the separate design publication; this report records the actual proof pair.

Root used one frozen executable per arm, one warmup and three measured samples
at each of 1, 2, 3, 4, 64 and 512 copies, rotating the first size each round.
These are repeated closed PermCS workloads with repeated run/state/allocator
origins, rather than one larger EVM message, a transaction batch or a block.
Both arms use 24 backend workers, 48 Rayon workers, release/native CPU flags,
985 source components and 998 components including the public bridge.

The fixed profile is Ordinary, chunk bits 8, x/y maximum 24, z maximum 16,
protocol 14 and log inverse rate 1. Program identity is
`404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`.
Input/output bits are 14/13, physical tuples have 56 words, and the maximum
source resource tuple has 52. Both arms have identical statements, headers,
native calls, proof lengths and per-size commitment domains.

## Measured results

| Copies | Baseline median, ms | Candidate median, ms | Candidate change |
| --- | ---: | ---: | ---: |
| 1 | 198.556 | 206.757 | +4.13% |
| 2 | 212.445 | 221.255 | +4.15% |
| 3 | 211.070 | 214.710 | +1.72% |
| 4 | 216.316 | 221.818 | +2.54% |
| 64 | 384.931 | 345.665 | −10.20% |
| 512 | 1,342.890 | 1,043.567 | −22.29% |

The packed Boolean capture/path is inactive at 1–4 copies in this panel. At
64 copies, the inclusive common quadratic layer median falls from 178.301 to
140.026 ms. At 512 copies it falls from 915.548 to 635.343 ms. The new
first-message span is present once at each large size: median 0.851 ms at
64 and 3.903 ms at 512, with respective sample ranges 0.657–1.194 and
3.227–4.419 ms. A new child span's duration is not the removed old span's cost.

An important control moves the other way. Source-fold medians rise from
10.480–10.651 to 15.725–15.937 ms across the six sizes, adding 5.202–5.353 ms.
The source-fold kernel's source is unchanged. This coexists with the small
whole-proof regressions and the larger common-stage gains. Nested spans and
differences of medians are not an exact additive timing decomposition.

Prove timing excludes packing, packed-input cloning, compilation, key
preparation, verification and negative checks. The first warmup costs
908.657/909.906 ms in baseline/candidate and is excluded from the table.
Compilation is separately 5.299/5.346 s and key preparation 20.107/20.090 s.
RSS is the cumulative process high-water mark. Three samples and their ranges
are descriptive evidence, not confidence intervals or representative-block
statistics.

## Independent static audit

All 38 retained runs report acceptance and rejection of the changed public
statement. All 19 corresponding baseline/candidate proofs match byte-for-byte,
including warmup. The three proofs within each size and the 1-copy warmup also
match. Six header pairs, six statement pairs and all validation records agree.

The audit checked frozen executable/library/source hashes, JSON/report
consistency, counts and repetition, header count blocks/alignment, proof sizes
and PCS lane footers. It did not invoke a prover, verifier, key setup, build or
oracle. Acceptance is the retained harness outcome, not new verification by
the auditor. The negative changes the first public packet tag from 89 to 88;
it is not an independently mutated semantic output/root claim.

Per copy there are 445 source visits, 17 native Keccak calls and 35 public rows.
One entry anchor remains unmultiplied. For n copies, visits are 480n + 1,
actual frame words 15,228n + 1, packed words 15,653n + 1 and port words
34,038n + 2. These recurrence checks pass in both arms. Saved results also agree
with root's separate `root-parity.json`.

## Baseline suitability and attribution limits

The old runtime is `e2801140530aeaf979251c57a074806ac17d1478`; `e16ec9b…` is
the harness ancestor. This comparison uses its frozen baseline executable,
not the unrelated topology candidate present in the same directory.
From e280 to candidate base `48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a`, the
only relevant source change is `MessageProofBridge.extend_frames` becoming
public with documentation; its body is identical. The frozen harness uses
`prepare`. Baseline `cubic.rs` exactly matches the candidate base (SHA-256
`1a6efe274f788b29c8c6745ca1b2e894687dc6ac493cb09ebbf6376359bdcc55`).
Candidate core `82e13b1d29040703e416266ee4b74d65b771ad1f` changes only
`cubic.rs`; no topology, fixed-XOR, matrix/program, lockfile or dependency-source
change is included. This makes the old runtime a valid semantic/representation
baseline, but not a perfectly isolated identical-bytecode timing control.

Compiler/features/profile/native flags match. Donor, primitive-field, PCS,
parallel and verifier dependency fingerprints match. The source path and three
local package fingerprints differ: macros, witness runtime and BitZ. This does
not demonstrate a dependency revision or identify a timing cause.

The unchanged
[adjacent-product wrapper](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/kernels/sumcheck.rs#L5-L13)
has the following native code in these actual frozen executables:

| `product_round` property | Baseline | Boolean candidate |
| --- | ---: | ---: |
| Function bytes | 4,058 | 4,352 |
| Instructions | 759 | 760 |
| Stack reservation, bytes | 528 | 920 |
| Instructions referencing `%rsp` | 52 | 115 |
| Carry-less multiply instructions | 66 | 66 |
| Out-of-line `Chain::fold` calls | 0 | 2 |

This reproduces the call/frame symptom previously seen in the topology probe.
It motivates a later isolated combination with the fixed-XOR kernel, but does
not prove that those calls cause all of the 5 ms source-fold difference or the
small-control regressions. No such combined experiment is claimed here.

At report time the candidate core is local/unpublished; no public candidate
source permalink is asserted. The implementation owner will publish its exact
source/design separately. Frozen executable hashes are baseline
`8a4aecbed89f6c69c117494fb56d9e05de218fa92718c08e59f82b0e38cb3c94`
and candidate
`4009962d55ed282407b82564d08ee10ddb9fe11e9a9f6b64d020bde187a56a9c`.
All 11 manifest file entries match. The raw report's historical `baseline_commit`
field is not runtime build provenance.

## Evidence

- Raw [baseline](data/boolean-first-message-runtime-baseline.json) and
  [candidate](data/boolean-first-message-runtime-candidate.json) reports.
- [Summary](data/boolean-first-message-runtime-summary.csv),
  [ranges and samples](data/boolean-first-message-runtime-ranges.csv) and
  [individual runs](data/boolean-first-message-runtime-runs.csv).
- [Artifact audit](data/boolean-first-message-runtime-audit.json),
  [source/build preflight](data/boolean-first-message-runtime-preflight.json),
  [proof hashes](data/boolean-first-message-runtime-proof-files.csv),
  [artifact hashes](data/boolean-first-message-runtime-files.csv) and
  [exact static call/frame record](data/boolean-first-message-runtime-product-round.json).

Proof binaries, large statements and audit scripts remain on HDD under
`/home/codex/work/evm-message-proof-artifacts/boolean-first-message-paired/`
and `boolean-first-message-independent-audit/`. Varied storage/mask results and
an adoption decision remain outside this report.
