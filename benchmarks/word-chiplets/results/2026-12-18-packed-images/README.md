# Packed-primary matrix and secondary image generation

For 1,048,576 nonoverflowing u64 ADD operations plus the actual entry receipt, packed-primary image generation reduces the measured fused matrix/secondary data-generation median from **20.51 to 4.96 ms**. Complete word proving moves from **260.32 to 244.96 ms**. This change does not include the separate factored-cubic optimization.

| Complete path | Prover median ms [min, max] | Verifier median ms |
|---|---:|---:|
| Word direct, frame evaluator | 260.32 [250.68, 316.30] | 4.57 |
| Word direct, packed primary evaluator | 244.96 [236.70, 295.01] | 4.52 |
| Old Rs64 without chiplet T2, reference-runtime control | 208.97 [202.85, 221.46] | 4.59 |
| Old Rs64 without chiplet T2, candidate-runtime control | 207.50 [202.43, 225.53] | 4.64 |

The word candidate remains about 18% slower than its matched old Rs64 control on this fixture. Overall word ranges overlap; the repeated data-generation phase has the clearer reduction. No EVM, mixed workload or peak-RSS improvement is claimed.

The [candidate evaluator](https://github.com/morgana-gpt/zoltraak/blob/60f7d3a7cb0b67765f86fa2d0f18755a05dab4b1/src/word_chiplets/dyadic.rs#L158-L235) uses the existing public dyadic source offsets to read contiguous primary columns. Identity rows copy slices; common XOR rows stream once; other rows retain their exact F64 coefficients/constants. Large tiles use bounded parallel blocks. Unwritten secondary padding stays zero. This changes how the prover constructs the same images, not either tiling, the matrix, keys, opening path, verifier hints or proof format.

Seven exact image comparisons cover arbitrary field coefficients, constants, zero/identity rows, four/five-term rows, zero-width components, unused chiplets and ragged counts around 16,384 and 65,536. Every output word, including padding, equals the existing frame evaluator. Thirteen invalid packed lengths reject. Both runtimes generate eight full salt-0-through-3 proof streams that are byte-identical across the runtime comparison. All sixteen sampled/warmup proofs and four additional diagnostic proofs verify; four freshly generated complete false-result proofs reject. Candidate and reference both reproduce the retained salt-1 anchors.

Four native and four Rayon workers, the System allocator and unchanged security/grinding settings are used. Each runtime runs a matched old/word pair with one warmup and three measured salts. Runs are serialized, candidate then reference. Complete proving includes packing, commitment/OOD, local protocols, the receipt argument and WHIR; witness generation and key/source preparation are outside the timer. The fused data-generation phase includes matrix evaluation, image allocation and secondary scattering, rather than T2 alone.

The candidate source is 60f7d3a7cb0b67765f86fa2d0f18755a05dab4b1; reference is the retained 662f894f4f5d15e6a8b65d6d8451178a6a8e4e67 runtime. Besides this data-generation change, the candidate contains the previously integrated account-admission helper module and a visibility adjustment in KV helpers; neither is invoked by the timed fixture. No manifest, security or arithmetic-kernel change is included. Source hashes, exact library hashes, commands and all samples are retained alongside this report.

The candidate optimized build and verifier-only consumer check pass. An initial root-manifest check could not resolve its absent local `.local/witness` development dependency; the maintained verifier-only `tools/evm-components` consumer was then used successfully, without changing the source or manifest. Retained artifacts and all proof bytes: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/packed-images-v1`.
