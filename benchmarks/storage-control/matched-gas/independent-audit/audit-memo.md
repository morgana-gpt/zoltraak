# Independent matched-gas artifact audit

Result: **PASS**. This was read-only SHA-256, JSON and arithmetic checking. No
build, key setup, EVM execution, verifier or prover was invoked. Cryptographic
acceptance below means the retained harness's result, not fresh verification.

The frozen frontend is `e86e4cf173207cf165eb6d4d465f48829bcce10d`, based on
backend source `73870a75ed506d76e104d8141cb7045d5756cd7c`. The source has 985
components and the fixed bridge adds 13, for 998. The report and manifests agree
on program identity `404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`.
Profile: Ordinary, chunk bits 8, x/y maximum 24, z maximum 16, protocol 14 and
log inverse rate 1.

## Evidence checked

- All 69 files from the original frozen storage-control provenance still match
  their exact sizes/hashes, including the restored original harness sources.
- All nine new build-manifest entries match: executable, five linked libraries
  and three frontend/support source files. The new executable SHA-256 is
  `a2cc3c5eacb6ab0ea39a05f4bf8639364c575c51ac8d6861b5452cb7a58b50f1`;
  frontend source SHA-256 is
  `db0a4f528405a7b7c77770b6ee8d378f0e17eff502be9b1e5be3bb2833133313`.
- Report runs/validation and its embedded manifest equal the separate files.
  There are exactly five case labels, one warmup and three rotated rounds:
  16 accepted flags and 16 changed-statement rejection flags. Every proof exists,
  has its reported size and agrees with its reported PCS lane footer.
- Three measured proofs per case are byte-for-byte identical. The original's
  warmup matches its measured proof too. There are five distinct proof hashes.
- Every base witness claim equals its separate independent claim. Literal
  public boundaries reconstruct from that claim alone. Original source counts
  come from saved frame-vector lengths; adapter counts come from fixed schemas.
  Multiplying all non-anchor counts and concatenating the public rows exactly
  reconstructs all five saved complete statements.
- One anchor remains at count 1. Each base public row ordinal a maps to a+kR
  in copy k. The mapping is bijective over 0…nR−1. Retained preflight and measured
  records agree on copy counts, gas, base validation and repetition checks.
- Per-copy and summed visits/Boolean rows/terms/ports/native Keccak counts
  reconcile. All five dyadic tile schedules, offsets, word/instance bits and
  packed-word totals replay exactly, **conditional on view partitions inferred
  from the saved headers**. Partitions agree across cases. Native component977
  contributes 25 extra checkpoint words per permutation to packing.

## Correct gas and case interpretation

`execution_gas` is **per copy**; `summed_execution_gas` multiplies by `copies`.
These values were independently computed as admitted gas minus claimed unused
gas, then compared with preflight and measured records.

| Case | Copies | Gas per copy | Summed gas | Public rows/addresses | Packed words | Proof bytes |
|---|---:|---:|---:|---|---:|---:|
| original_x512 | 512 | 14,749 | 7,551,488 | 17,920 /0…17,919 | 8,014,337 | 284,353 |
| storage_32_sload_x448 | 448 | 16,853 | 7,550,144 | 13,888 /0…13,887 | 11,269,889 | 276,161 |
| storage_32_sstore_x188 | 188 | 40,166 | 7,551,208 | 5,828 /0…5,827 | 9,547,393 | 264,577 |
| storage_4096_sload_x448 | 448 | 16,853 | 7,550,144 | 13,888 /0…13,887 | 20,597,697 | 281,409 |
| storage_4096_sstore_x188 | 188 | 40,166 | 7,551,208 | 5,828 /0…5,827 | 18,145,009 | 272,481 |

SLOAD is -0.01780% and SSTORE -0.003708% from the original's summed gas.
These are deliberately repeated closed PermCS workloads with repeated
run/state/allocator origins. Each SSTORE copy starts from original 5 and writes 9.
They are not sequential transactions sharing updated state, one larger EVM
message or a complete block. Summed-gas/time is a descriptive workload proxy;
different copy counts also multiply account/code/public overhead differently.

## Publication caveats

The existing negative changes `read_once[0][1]`, packet tag 89 to 88. It is not
an independently mutated semantic storage-root/output/gas claim. Neither that
verification nor positive verification was rerun by this audit.

Repeated frame values are not serialized in these artifacts. Exact cloning
and address remapping are checked by source review and retained checker flags,
not independently decoded from hidden proof values. Header replay reconstructs
packing geometry, not the compiled key's view metadata. The program digest is
cross-checked among records, not regenerated through fresh key setup. This
artifact audit does not independently rebuild MPT roots or execute EVM semantics.

The new build is fixed across all five cases. Its `rcs` and `serde_json` rlib
hashes differ from the earlier study build; `tracing`, `parallel` and verifier
hashes match. Git changes between the recorded commits are only the benchmark
frontend and its README. Thus no claim of byte-identical old/new backend builds
is made. All nine entries match the new frozen build manifest.

The [repetition and integer-balance algorithm is published](https://github.com/morgana-gpt/zoltraak/blob/8d482c38d6a29a400a24d276aa3ca5a0157ec251/benchmarks/storage-control/storage_control.rs#L33-L151).
At audit time the remote branch still points to 8d482c3; local frozen e86e4cf is
unpublished and differs from 8d only in the leading explanatory comment. Its
eventual publisher should add the final exact source permalink.

`proof_runs: 0` in the build manifest describes pre-measurement preparation;
the measured report contains 16 later runs. Phase spans nest and RSS is cumulative
process high-water, so this audit makes no causal timing attribution.

`audit.json` contains the structured result. CSVs bind all proof files, case
inputs/layouts, old frozen files and the new build. `audit.py` reproduces the
read-only checks. `SHA256SUMS` binds this evidence bundle.
