# Grouped fused coefficient verification

The candidate shares visit-prefix equality factors and skips unused prover-only coordinate-image computation. It adds no hint or proof message. Both processes verify the same retained proof bytes.

| Fixture | Baseline verifier ms | Grouped verifier ms |
| --- | ---: | ---: |
| n65536_equal_few_big | 4.734 | 4.569 |
| n4096_equal_many_tiny | 40.506 | 10.133 |
| n65536_equal_many_tiny | 46.799 | 11.174 |
| n65536_field_dominant_many_tiny | 90.686 | 19.703 |
| single_add_65536 | 3.600 | 3.512 |

Each process uses four native/four Rayon workers, System allocation, one warmup and three repetitions of each fixed salt-one proof. This is complete verification including online layout/descriptor construction and cleanup; source/key construction, file reads and proving are outside the timer. The measurements combine both implementation changes and do not isolate their individual contributions.

All five proofs verify in both processes, including warmups; all ten trailing-data controls reject. Separately, 729 mathematical/full checks and 22 forgery controls pass. Six retained factored proofs plus one legacy proof remain byte-identical. These are executable checks, not formal Lean theorems.

No proving-time or whole-process-memory gain is claimed. Public descriptor and plan traversal remain; this is not a logarithmic verifier. See [the exact identity](../../../../docs/word-chiplets-fused-coefficients.md). Native artifacts and logs remain outside Git at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-coefficients-v1`; accompanying raw samples and manifest pin the actual baseline/candidate libraries and drivers.
