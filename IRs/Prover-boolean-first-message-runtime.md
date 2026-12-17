# Original-Boolean first-message runtime comparison

Status: **combined source-kernel comparison pending**. The original panel shows
lower prove time at 64 and 512 repeated workloads; the matched-gas storage
panel improves all five large cases. Across both panels, 70 saved actual runs
yield 35 byte-identical baseline/candidate pairs. Small controls remain slower,
and an unchanged source-fold kernel has a different generated call/frame pattern.
This report makes no adoption or general EVM throughput claim.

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

## Matched-gas storage comparison

Root also ran the exact generic driver at
`e86e4cf173207cf165eb6d4d465f48829bcce10d`, with a fresh frozen baseline and
the same Boolean candidate library. Every storage copy accesses eight distinct
initially cold slots. The maps have 32 or 4,096 populated slots; selected values
start at 5, and stores change them to 9 followed by a separate warm output read.
These copies repeat closed workloads from the same initial roots; they are not
sequential transactions observing earlier copies' updated values.

Original copies charge 14,749 execution gas each, loads 16,853 and stores
40,166. Their respective aggregate charges are 7,551,488, 7,550,144 and
7,551,208, matched within 0.018%. These are execution-gas normalization figures,
excluding signed transaction admission/fees; they do not establish block
throughput. `execution_gas` in the raw record is per copy and
`summed_execution_gas` is the aggregate.

| Case | Baseline median, ms | Candidate median, ms | Candidate change |
| --- | ---: | ---: | ---: |
| Original ×512 | 1,209.024 | 958.375 | −20.73% |
| 32-slot SLOAD ×448 | 2,225.821 | 1,587.043 | −28.70% |
| 32-slot SSTORE ×188 | 1,920.388 | 1,387.660 | −27.74% |
| 4,096-slot SLOAD ×448 | 3,958.690 | 2,803.413 | −29.18% |
| 4,096-slot SSTORE ×188 | 3,433.009 | 2,426.880 | −29.31% |

| Case | Common layer before, ms | Common layer after, ms | New first-message median, ms |
| --- | ---: | ---: | ---: |
| Original ×512 | 847.794 | 574.669 | 3.794 |
| 32-slot SLOAD ×448 | 1,767.263 | 1,100.696 | 8.446 |
| 32-slot SSTORE ×188 | 1,515.984 | 935.339 | 8.640 |
| 4,096-slot SLOAD ×448 | 3,310.782 | 2,080.041 | 14.732 |
| 4,096-slot SSTORE ×188 | 2,814.144 | 1,738.586 | 12.105 |

The first-message path is active once in each measured large case. The
source-fold control still regresses: its per-case medians rise from
9.710–10.661 to 15.515–17.265 ms, adding 5.711–6.688 ms. Disassembly of the
actual generic executables reproduces the same pattern in the unchanged
`product_round`: baseline 4,058 bytes/528-byte stack/zero `Chain::fold` calls,
candidate 4,352 bytes/920-byte stack/two calls. No combined-candidate result or
causal attribution is claimed here.

Each arm has one warmup and three measured samples for each of five cases.
Baseline runs precede candidate runs in one root-controlled quiet window;
within each arm the starting case rotates each round. This is a separate
measurement session from the first panel; its absolute baseline latency
should not be treated as identical. Setup/packing/verification remain outside
the prove timer. All ranges and individual samples are retained.

The second panel adds 32 saved acceptance/changed-coordinate rejections and
16 exact proof pairs. All five header pairs, five statement pairs and semantic
validation records agree. Typed base claims reconstruct the repeated public
statements exactly, including count multipliers, address ranges and one anchor.
Ten packing replays match, conditional on the headers' inferred view partitions;
no compiled key shape is regenerated. Repeated frame values are not serialized,
so exact source cloning and adapter remapping remain source-reviewed invariants
supported by the saved repetition checks. No new verification was run here.
The combined 70-run/35-pair count is a count of actual generation/verification
runs, not distinct statements or independent statistical observations.

The fresh baseline executable is
`a2cc3c5eacb6ab0ea39a05f4bf8639364c575c51ac8d6861b5452cb7a58b50f1`;
the generic candidate is
`2c15e694306e8685c26a489115abc91b0ba3971a05197469226b6a8ebeb765e1`.
Both frontends use exact e86 source/support bytes. Comparing their backend
source trees leaves only `cubic.rs` changed, removing the earlier panel's
bridge-visibility difference. Compiler/features/profile/native flags and core
donor/field/PCS dependencies match; three local package fingerprints and build
paths still differ. This strengthens the source comparison without proving
complete bytecode-level timing isolation. All root-manifest input/build hashes
match, including genuine witnesses, independent claims and component source.

Varied storage results support the large-workload effect, while small controls
and source-fold drift remain part of the evidence. Adoption stays pending the
separate combined candidate/source-kernel comparison.

## Independent static audit of the first panel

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

## First-panel baseline suitability and attribution limits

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

At initial report time the candidate core is local/unpublished; no public candidate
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

The storage panel has its own raw [baseline](data/boolean-first-message-runtime-storage-baseline.json)
and [candidate](data/boolean-first-message-runtime-storage-candidate.json) reports,
[summary](data/boolean-first-message-runtime-storage-summary.csv),
[ranges](data/boolean-first-message-runtime-storage-ranges.csv),
[runs](data/boolean-first-message-runtime-storage-runs.csv),
[audit](data/boolean-first-message-runtime-storage-audit.json),
[case/count layout](data/boolean-first-message-runtime-storage-cases.csv),
[proof hashes](data/boolean-first-message-runtime-storage-proof-files.csv),
[artifact hashes](data/boolean-first-message-runtime-storage-files.csv),
[root manifest](data/boolean-first-message-runtime-storage-root-manifest.json),
[root parity](data/boolean-first-message-runtime-storage-root-parity.json) and
[fresh generic disassembly](data/boolean-first-message-runtime-storage-product-round.json).

Proof binaries, large statements and audit scripts remain on HDD under
`/home/codex/work/evm-message-proof-artifacts/boolean-first-message-paired/`
and `boolean-first-message-independent-audit/`. Storage counterparts live under
`boolean-first-message-storage/` and `boolean-first-message-storage-independent-audit/`.
Further workloads/masks, combined-candidate results and an adoption decision
remain outside this report.
