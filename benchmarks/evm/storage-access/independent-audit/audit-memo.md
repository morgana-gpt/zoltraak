# Independent storage-control artifact audit

Result: **PASS**. This audit read files, computed SHA-256 hashes and checked JSON.
It invoked no key setup, prover, verifier, EVM execution or fixture generator.
Cryptographic acceptance is therefore the retained harness result, not a second
verification performed by this audit.

The frozen source/build commit is `73870a75ed506d76e104d8141cb7045d5756cd7c`.
The source has 985 components; the fixed public bridge adds 13, giving 998.
The report, case manifest and frozen provenance agree on one program identity:
`404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`.
Profile: Ordinary Boolean backend, chunk bits 8, x/y maximum 24, z maximum 16,
protocol version 14 and log inverse rate 1. This is admitted-message evidence,
not a signed-transaction or complete-block claim.

## Checks

- All 69 frozen file sizes and hashes match, including the component source,
  separate claims, plans, witnesses, metadata, manifest and executable.
- All nine entries in the build manifest match: executable, five linked
  libraries and three harness source files. The frozen executable SHA-256 is
  `ea9ddd05a2db6e6a4396ae7d1dbdfa62555919507c182b5954238da6e2b03984`;
  source JSON SHA-256 is
  `bcd0ab46feaa333f62962ca3bf78575cbbf52fd0719681e00e64e848d995801f`.
- The measured report exactly contains the separate runs and validation JSON,
  and its embedded manifest equals the frozen case manifest.
- The schedule is one warmup plus three rotated rounds across all 12 cases:
  37 saved accepted proofs and 37 saved changed-statement rejection flags.
- Every reported proof file exists and has the reported byte length. Each
  case's three measured proofs are byte-for-byte identical. The warmup also
  matches its case. There are 12 distinct proof hashes across the 37 files.
- Each separate typed claim equals the corresponding witness claim. The audit
  independently constructs literal authorization/environment/set/history packets,
  roots, allocator endpoints and public summary. All 12 initial/final boundaries
  match the saved validation records.
- Original visit counts come from frame-vector lengths. Fixed adapter counts
  and all read-once rows are then reconstructed from the claim: all 12 complete
  statements match exactly. Each has 31 public rows and 32 adapter visits.
- Frame lengths, source visits and witness words reconcile with the saved
  validation. The packed-word totals additionally include 25 checkpoint words
  per actual native Keccak visit. The detected native component is ID 977.
- All 12 deterministic dyadic tile schedules, offsets, instance/word bits and
  packed totals reconstruct exactly, **conditional on the Boolean/native view
  partitions inferred from the retained header**. Those partitions are
  consistent across all cases. This does not independently validate the
  compiled key's view metadata. No compiled key was loaded or regenerated.
- Proof final-byte lane counts, PCS minimum-stack rounding, written words and
  reported header domains reconcile for every run.

## Limits that must accompany publication

The harness's negative check flips `read_once[0][1]`: the initial packet tag
changes from 89 to 88. Thus “changed public statement rejected” is accurate;
“changed semantic output/root claim rejected” would overstate this run. Harness
source is frozen locally and unpublished at this audit time; the publication
owner should supply its eventual verified source permalink.

The graph/program digest is cross-checked among retained records, not recomputed
through prohibited fresh key setup. This audit also does not independently
rebuild MPT roots or check the EVM semantics of each claim. Those are distinct
from artifact identity and statement reconstruction.

`no_proofs_generated` in frozen provenance and `proof_runs: 0` in the build
manifest describe preparation before measurement. They do not negate the 37
later measured runs. Timed spans nest; reported RSS is the cumulative process
high-water mark. No timing causality is inferred here.

`audit.json` is the machine-readable summary. `proof-files.csv` records every
proof hash; `cases.csv` records claim/statement/header/proof hashes and layout;
`frozen-files.csv` and `build-files.csv` record the unchanged inputs.
`audit.py` reproduces this read-only audit. `SHA256SUMS` binds these audit files.
