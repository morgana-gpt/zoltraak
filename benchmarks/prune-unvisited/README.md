# Removing unvisited components: diagnostic experiment

This experiment compares the final adopted prover on the full EVM catalogue with a benchmark-specific restriction containing only components whose authenticated base visit count is positive. It changes the program/key and is not an optimization claimed sound for arbitrary EVM messages. No production prover code is changed.

Both arms link the same frozen native runtime, with Ordinary Boolean profile, protocol 14, chunk 8, x/y maxima 24, z maximum 16, inverse-rate log 1, 24 backend workers and 48 Rayon threads. The base witness and independently supplied public claim are fixed. Every retained witness frame, local equation and subcircuit hint is unchanged; deleting empty frame lists does not change total executed work.

## Projection and ABI

Select positive-count components in original order and compact their indices. The entry anchor is retained. Ordinary port labels remain opaque and unchanged. The backend requires the entry receipt and distinguished Keccak receipt to encode their physical component positions, so those two labels must be rebound in the corresponding constant call ports. No witness word is rewritten. The driver rejects a new ABI label that aliases any other used call label in the actual fixture, validates the projected source (including canonical Keccak ABI), checks all base local equations and verifies full integer tuple balance with the actual public boundaries.

The one-copy preflight retains 120 of 998 total components, removing 878. Entry index 985 becomes 108 and Keccak index 977 becomes 107. Five port occurrences are updated: three Keccak callers, its receipt and the singleton entry receipt. All other ports are unchanged. Public message claims and public read-once rows are identical between arms.

Repeat this closed fixture at 1, 512 and 2,048 copies. Public addresses are disjoint between copies; private state/run/allocator origins and EVM warmth reset. This is not a block, a transaction batch, or one larger EVM message. All retained frames are checked against their base clones; nontrivial repetitions have full integer tuple-balance and duplicate-address rejection checks. Source equations are checked on the base and all actual frames for small sizes.

## Timing

Each arm runs in a fresh process: one cold one-copy invocation, then three rotated samples per size. The proving timer starts after packed-buffer cloning and stops before verification. Compilation, key preparation, frame validation/repetition, packing and verification are excluded from prove_ms and retained separately. First-use map costs remain inside the cold proving call. Phase spans are inclusive; do not add children to parents. The run is serialized under a 24 GiB address-space ceiling with at least 32 GiB available host memory.

Every proof is verified against its arm's program/key, and the changed public tag 89→88 must reject. Measured proofs must be identical within each arm/size. Proofs across the two different keys are not expected to match. Full-arm proofs are additionally compared against the earlier adopted-runtime artifacts. Dimensions, graph size, packing, PCS domains, setup/cold times and memory remain visible to explain any gain.

## Build and run

The retained host runtime manifest is `/home/codex/work/lean/.local/integrated-lazy-prover/manifest.json`. It pins the actual native rlibs and their feature/profile fingerprints. Rebuilding on another host requires its own native runtime manifest; do not silently substitute another library into the recorded cohort.

```sh
python3 benchmarks/prune-unvisited/build.py RUNTIME_MANIFEST.json OUTPUT_DIRECTORY
RAYON_NUM_THREADS=48 RCS_BOOLEAN_MATRIX_EVALUATION=parallel \
  OUTPUT_DIRECTORY/experiment-native SOURCE.json WITNESS.json INDEPENDENT_CLAIM.json \
  RESULT_DIRECTORY prove full 1,512,2048 3
# Run the second arm serially with the same executable and input files:
RAYON_NUM_THREADS=48 RCS_BOOLEAN_MATRIX_EVALUATION=parallel \
  OUTPUT_DIRECTORY/experiment-native SOURCE.json WITNESS.json INDEPENDENT_CLAIM.json \
  SECOND_RESULT_DIRECTORY prove pruned 1,512,2048 3
```

Generated circuit exports, witnesses, binaries and proofs remain on HDD outside Git. The [short result](result.json) and [all twenty timing samples](samples.csv) retain the numeric evidence.

## Quick result

Deleting unvisited components does not materially improve bulk proving in this fixture. The catalogue shrinks from 998 to 120 components and key preparation from 19.76 s to 1.87 s. Input/output axes remain 14/13 and tuple width 56; the component axis shrinks from 10 to 7 bits. Graph nodes shrink from 815,983 to 154,785. Packed sizes and PCS domains remain identical.

| Copies | Full median ms [range] | Pruned median ms [range] | Median change |
| ---: | ---: | ---: | ---: |
| 1 | 132.8 [130.5–135.8] | 112.0 [109.7–114.3] | -15.7% |
| 512 | 730.3 [721.5–854.2] | 722.9 [699.4–891.0] | -1.0% |
| 2,048 | 2633.9 [2569.0–2691.3] | 2684.4 [2663.8–2755.4] | +1.9% |

At 2,048 copies the common-reduction median remains 1.786 → 1.814 s. The roughly 35 ms inactive-matrix evaluation disappears, while the dominant visited-work cost remains. Other phase timings vary; three samples do not justify attributing the small bulk difference to pruning. The one-copy cold samples are 194.9 → 187.0 ms, separate from warm medians and key setup.

All twenty proofs verify and reject the altered public tag. All ten full-arm proof bytes match the earlier final runtime. Within each arm/size the proof bytes are identical; projected public statements and reindexed packing headers match across arms. Original witness frames and local equations are unchanged; only five constant entry/Keccak ABI port occurrences are rebound. Raw artifacts, manifests and full profiles remain at the HDD path and hashes recorded in result.json. This was a sanity check; no production change or further optimization is adopted.
