# Canonical mock comparison: source fragmentation exposes a large factored regression

The current direct factored opening is unsuitable as a general default. It helps these large few-component mocks, but spreading identical work across many active source components makes its prover tens to hundreds of times slower. Dense occupancy and logical inputs are unchanged between the source layouts. The baseline dense opening remains available and no default was changed.

| Workload | Source layout | Dense prover median [range], ms | Factored prover median [range], ms |
|---|---|---:|---:|
| Equal, base 4,096 | Few big | 43.62 [33.63–50.60] | 41.82 [37.66–43.42] |
| Equal, base 4,096 | Many tiny | 25.14 [17.13–36.11] | 3,495.73 [3,422.85–3,504.00] |
| Equal, base 65,536 | Few big | 129.52 [122.84–135.64] | 98.76 [95.75–110.01] |
| Equal, base 65,536 | Many tiny | 130.19 [128.42–133.46] | 3,626.18 [3,576.17–3,647.35] |
| Field dominant, base 65,536 | Few big | 121.25 [112.32–123.53] | 105.65 [88.09–107.05] |
| Field dominant, base 65,536 | Many tiny | 107.85 [101.77–135.31] | 7,148.86 [7,125.42–7,204.33] |

Equal workloads have `base` calls to each of FieldMul64, And64 and Add64. Field-dominant totals are 172,032 / 12,288 / 12,288, respectively. Both source layouts register 256 components per family, 768 total. Few big activates one per family; many tiny distributes the same globally indexed records evenly across all 256. Actual final-carry words are committed for Add: Field/And use three primary words, Add uses four. The first operand has the same nonunit K coefficient and affine constant in every source component.

Each key gets one warmup and three fresh salted measured proofs. Every salt supplies identical logical records to both modes and both layouts; canonical logical hashes are checked across partitions. Key/witness generation and verification are outside the prover timer. The timer includes packing, public linear transport, local arithmetic, closing reduction and WHIR. These mocks do not contain a resource/call permutation plan in either mode. This is a full authenticated arithmetic mock comparison, not an EVM or old-RCS mixed-workload comparison.

The run uses System allocation, four native and four Rayon workers, rate 1, 128-bit challenges and unchanged pinned security/grinding parameters. Modes have different key-bound transcript domains, and source layouts have different public keys. Grinding variance is visible, especially in the small dense case; the three samples do not establish that source fragmentation speeds up the dense prover. The multi-second factored regression is much larger than this variance.

## Basis geometry and where the time goes

The factored PCS represents each additive map using 128 scalar coordinate terms. Different public source fragments create distinct supported points/maps even when they feed the same dense chiplet family. The [diagnostic geometry fields](https://github.com/morgana-gpt/zoltraak/blob/075ae94e3cdf4a2d2d54a84a7be34a98cc9391f5/src/word_chiplets/word_opening.rs#L75-L98) record the retained basis geometry:

| Workload/layout | Point terms including OOD | Additive maps | Scalar basis terms | Initial A payload |
|---|---:|---:|---:|---:|
| Equal, few big, either size | 4 | 7 | 900 | 0.879 MiB |
| Equal, many tiny, either size | 769 | 1,792 | 230,145 | 224.751 MiB |
| Field dominant, few big | 10 | 14 | 1,802 | 1.760 MiB |
| Field dominant, many tiny | 2,305 | 3,584 | 461,057 | 450.251 MiB |
| Dense mode, every case | 2 | 0 | 2 | 2 KiB |

There are 64 public lane rows, so the derived A payload is 64 × scalar terms × 16 bytes. This is one internal matrix, not total allocation or peak memory. The largest observed child RSS was 3.86 GiB, with a 24 GiB address-space cap. The single run completed in 125.77 seconds, including warmups, verification and malformed-proof controls.

At equal base 65,536, factored few-big PCS costs 63.39 ms; factored many-tiny PCS costs 3,581.80 ms. For field-dominant many-tiny it costs 7,078.27 ms. Sparse pullback preparation also grows, but is much smaller: 0.09 → 18.74 ms for equal and 0.17 → 36.90 ms for field dominant. The local arithmetic receives the same family invocation totals and occupancy. The large regression is in the current factored PCS implementation after source fragmentation, not a loss of dense arithmetic occupancy.

Factored mode still eliminates the preliminary full-primary sumcheck and its dense table pair. At the large sizes those two F128 tables would total 32 MiB. Eliminating them does not offset the much larger factored basis for many tiny sources. No conclusion here says the public adjoint algebra requires this basis expansion; it is a property of the current representation/kernels.

## Verifier and occupancy

| Workload/layout | Dense verifier median, ms | Factored verifier median, ms |
|---|---:|---:|
| Equal 4,096, few big | 4.58 | 3.93 |
| Equal 4,096, many tiny | 234.70 | 42.82 |
| Equal 65,536, few big | 5.64 | 4.77 |
| Equal 65,536, many tiny | 235.74 | 48.65 |
| Field dominant 65,536, few big | 6.47 | 4.95 |
| Field dominant 65,536, many tiny | 567.86 | 94.32 |

Both verifiers incur additional public-key contraction work with more source fragments. Factored verification is faster here, while its prover becomes far slower. These are separate tradeoffs.

Within each workload, both layouts and modes have the same primary word count and dense image geometry:

| Workload | Primary words | Live / padded image words | Field / And / Add occupancy |
|---|---:|---:|---|
| Equal 4,096 | 40,960 | 45,056 / 45,069 | 100% / 100% / 100% |
| Equal 65,536 | 655,360 | 720,896 / 720,909 | 100% / 100% / 100% |
| Field dominant 65,536 | 602,112 | 614,400 / 917,517 | 65.625% / 75% / 75% |

Padded image totals include 13 dummy words for registered, unvisited chiplet kinds. Between equal and field-dominant workloads, family mix, primary width totals and intrinsic arithmetic costs differ; that cross-workload difference is not a load-balancing measurement. The valid comparison for fragmentation is between layouts within one workload.

## Validation and reproduction

All 48 sampled complete proofs verified. Another 48 actual malformed proofs rejected, covering changed Field, And and Add results and changed Add final-carry bits in every fixture/mode. No broad suite repeat, tuning, axis change or default switch followed this measurement.

Source commit is `075ae94e3cdf4a2d2d54a84a7be34a98cc9391f5`. The experiment uses the [current canonical opening_profile generator](https://github.com/morgana-gpt/zoltraak/blob/075ae94e3cdf4a2d2d54a84a7be34a98cc9391f5/benchmarks/word-chiplets/opening_profile.rs#L17-L66), not the earlier three-port Add load driver. The library and actual word-transport Cargo target were compiled with the pinned factored PCS fork. Exact library hashes, Cargo records, compiler/run commands, worker settings and cap are in [manifest.json](manifest.json). Full profiles and controls are in [report.json](report.json), aggregate statistics in [summary.json](summary.json), and retained proof hashes in [proofs.json](proofs.json). Binaries and proofs remain outside Git in the artifact directory recorded by the manifest.
