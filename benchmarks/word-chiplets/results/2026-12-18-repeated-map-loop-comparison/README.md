# Bounded repeated-map loop follow-up

The checked map-only cleanup reduces the repeated prototype's measured costs,
but the prover remains substantially slower than its fresh controls. This is a
separate two-workload run; the [initial complete arithmetic/EVM comparison](../2026-12-18-repeated-block-comparison/README.md)
remains unchanged. No EVM timing was repeated after this cleanup.

Complete prover medians, milliseconds:

| Workload | Old RCS/Rs64 | Dyadic factored | Dyadic staged | Repeated map with loop cleanup |
|---|---:|---:|---:|---:|
| Few large | 126.62 | 117.40 | 174.74 | 352.96 |
| One million ADD | 224.72 | 220.02 | 340.19 | 702.89 |

Complete verifier medians, milliseconds:

| Workload | Old RCS/Rs64 | Dyadic factored | Dyadic staged | Repeated map with loop cleanup |
|---|---:|---:|---:|---:|
| Few large | 4.95 | 4.88 | 6.84 | 126.73 |
| One million ADD | 4.60 | 4.54 | 5.72 | 323.28 |

The prior repeated medians were 400.29 and 786.91 ms. Control medians are also
lower in this later run, so the complete difference must not all be attributed
to the cleanup. Workloads, four balanced measured salts, warmup, four native
and four Rayon workers, System allocator, 24 GiB cap and security parameters
are unchanged. Witness and key generation remain outside complete proving;
packing, commitment/OOD, local chiplets, resource permutation, linear opening
and producer return cleanup remain included.

The implementation skips zero constants and specializes unit/base-field
coefficients. Its segmented writer resolves a row's output segment once when
the complete visit range fits there; generic crossing/overlap behavior retains
the exact fallback. It changes no Phi map, local protocol, program key,
challenge order or closing protocol. The [source and complete gate](https://github.com/morgana-gpt/zoltraak/blob/fce02ac190bab9aa490d82f3ae2fe55933403049/benchmarks/word-chiplets/results/2026-12-18-repeated-map-fast-gate/README.md#L3-L32)
record the actual candidate compiled at
`14fece9515081d3c776b71140f4c426b01efb9a0` and its frozen 92-library runtime.

Repeated-mode independent phase medians, milliseconds:

| Workload | Matrix application | Batching and adjoint | Opening |
|---|---:|---:|---:|
| Few large | 11.17 | 130.12 | 138.55 |
| One million ADD | 30.14 | 305.59 | 227.84 |

The corresponding initial matrix medians were 36.41 and 89.38 ms. Dense
terminal-weight preparation and full-primary opening remain large costs.
These separate phase medians do not add to the outer medians. Further source
analysis targets structural-zero image rows and exact functional adjoints;
neither change is part of this run.

All 40 sampled valid proofs verify; eight traced repeats preserve bytes,
20 freshly generated false proofs reject, 40 trailing-byte controls reject
and 20 wrong-mode controls reject. All 12 retained old/factored/staged anchors
for the mixed workload match. Additionally, every one of the 60 unique valid
or false proof files in these two conditions is byte-identical to its initial
runtime counterpart. The [cross-runtime hashes](baseline-stream-comparison.json)
record that comparison. The independent complete gate retains its 42 repeated
streams and all old comparator streams, and the verifier-only build passes.

[Manifest](manifest.json), [summary and ranges](summary.json),
[mixed raw report](few_large.json) and [ADD raw report](million_add.json) retain
all commands, actual library/input/proof hashes, stage profiles and controls.
The timing driver uses the identical source/frames/receipt as the initial
experiment. Four-sample ranges are descriptive, not confidence intervals.
Executables and proofs remain outside Git in `repeated-map-fast-matched-v1`.
Verifier time is still deliberately nonsuccinct, and no default backend changed.
