# Homogeneous ADD after stack preallocation

The current combined word prover measures **205.57 ms**, versus **211.04 ms** for old Rs64 without chiplet secondary tiling, on the same frozen runtime. The ranges overlap; this shows comparable performance on this homogeneous fixture, rather than a general speed advantage.

| Complete path | Secondary tiling | Prover median ms [min, max] | Verifier median ms |
|---|---|---:|---:|
| Old Boolean R1CS, Rs64 | No | 211.04 [203.74, 232.99] | 4.57 |
| Current word direct | Yes | 205.57 [192.93, 238.86] | 4.52 |

Each proof covers 1,048,576 nonoverflowing u64 additions plus the same actual entry receipt. Four native and four Rayon workers, the System allocator and unchanged security/grinding settings are used. One warmup and three measured salts are retained per backend. Complete proving includes packing, commitment/OOD, local checks, the receipt argument and WHIR opening; witness generation and key/source preparation are outside the timer. This is not an EVM or signature-validation benchmark.

This runtime combines the previously checked packed-primary image evaluator and factored cubic reducer with the checked row-grain RS64 fold and a small stack-allocation change. The [allocation change](https://github.com/morgana-gpt/zoltraak/blob/c91683ecb104e042d7470f5313e06d9d9431424b/src/word_chiplets/word_opening.rs#L104-L126) reserves the already known public written length before collecting F64 words. It preserves every word and zero-padded suffix. The earlier measured resize scope took 19.752 ms and doubled capacity to 6,291,458 words; the new diagnostic takes 0.033 ms with capacity fixed at 3,211,264 words before/after padding. That is an actual capacity/span observation, not a peak-RSS measurement or a sum of stage medians.

The current diagnostic separately measures stack collection at 2.596 ms and base PCS commitment at 45.847 ms. Median complete commitment/OOD is 51.84 ms, and median fused matrix/secondary image generation is 4.69 ms. Compared with the earlier combined 230.24 ms word run, this runtime includes both row-grain folding and preallocation; the entire outer difference is not assigned to allocation alone.

All eight sampled/warmup proofs and two byte-identical diagnostic proofs verify; both actual false-result proofs reject. All eight old/direct streams are byte-identical to the prior combined runtime. Additional full arithmetic checks pass 28 cases and reject 105 negative controls per runtime, with six Mask streams and the million-ADD anchor byte-identical across runtimes. Seven exact affine-image/reference cases also pass. No key, transcript, verifier hint, proof stage or format is changed.

This homogeneous result does not establish that arbitrary component fragmentation is cheap. The matched ADD/AND study has a separate adversarial skew condition and shows an unresolved composed-opening cost; see the benchmark guide and that report. Dense chiplet occupancy alone is insufficient evidence that the load-balancing problem is solved.

`report.json` retains all samples and the byte-identical traces including actual span fields. `runtime-manifest.json` binds libraries and commands to source 7780152c65e3ca9e463449ac5ff0710b1a0b9e7c; arithmetic manifests retain the independent control commands and proof hashes. Full frozen artifacts and proof bytes are at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/combined-preallocation-v1`.
