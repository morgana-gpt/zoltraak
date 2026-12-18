# Packed first frontier: complete-proof controls

The first local-word frontier response now reads packed K words directly. After its first challenge it creates half-sized E tables and uses the existing remaining rounds. The staged transcript, security parameters, full-polynomial response and verifier are unchanged. This is a prover implementation change, not operation-round fusion.

The standard suite preserved all 20 short and four retained large staged proof streams byte for byte, plus both legacy dense/factored streams. All 80 malformed/trailing controls and four actual generated false proofs were rejected. Counts include zero, one, odd prefixes and the 63/64/65 boundary; source-width and repeated-expression fixtures exercise selector overlap. Mandatory paired-E permutation obligations remain included in the standard suite.

A separate transport-only harness preserves eight additional complete streams, with 24 rejection controls per runtime. Its original Φ points have two or three more coordinates than the live address cube. It combines distinct query suffixes, shared suffixes with different first coordinates, and native plus Φ functionals on the same port. It covers N = 0, 1, 3, 63, 64, 65, 127, 129. These are transport controls and do not claim opcode semantics.

The input scale and all original high zero-address selectors stay inside Φ. Family batching and the first sumcheck mixture stay outside Φ. For an odd live prefix the missing sibling is zero, and the quadratic coefficient and bound table receive the same correction. Prepared nibble maps combine compatible terms once per port/suffix before evaluation.

Implementation: [packed response and binding](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/packed_frontier.rs#L136-L300), [staged integration](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/staged.rs#L419-L471). Reproduction is retained in `packed_frontier_check_run.py`; `summary.json` records the exact compiled runtime hashes. The harness had a compile-only type-inference preflight failure, fixed before any proof execution. No final control failed.

No performance claim is made here. Scalar handoffs remain bounded, but public layout traversal is separate from trace length; this change adds neither a proof hint nor a logarithmic-verifier guarantee for arbitrary public plans. Matched timing against the already implicit T1/T2 implementation follows separately.
