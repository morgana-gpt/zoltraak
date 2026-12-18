# Connected direct-word EVM loop: proof gate

This gate executes actual bytecode through the existing direct word opcode
sources, with one shared stack/code/bitmap history and one connected control
chain. All nine complete proofs accept: 1, 3 and 65 iterations under direct,
staged and fused transport. All 27 generated false proofs reject. The six
direct/staged streams are byte-identical to the previous backend. This is a
correctness gate; its individual timing observations are not a comparative
performance benchmark.

## Execution and resource boundary

The bytecode pushes a full 256-bit accumulator and a four-byte counter. Each
iteration performs JUMPDEST, SWAP1, PUSH32, ADD, PUSH32, XOR, SWAP1, PUSH1,
SWAP1, SUB, DUP1, PUSH1 and JUMPI. The final branch falls through to POP and
STOP. Arithmetic is modulo 2²⁵⁶. The recurrence is
accumulator := (accumulator + increment) XOR mask, with counter decreasing
by one. Constants contain 0x5B bytes inside PUSH data; the initial bitmap
scanner skips them rather than accepting every such byte as JUMPDEST.

The program uses the complete 344-source catalogue, with twelve visited
source bodies. Witness generation obtains every operand and previous
timestamp from an actual history map, updates that map from the component's
resource messages, and independently checks the stack, gas, PC and next
control message against bytecode execution. It does not independently pick
arithmetic frames or dispatch successors.

The public statement fixes the initial control, four zero stack cells,
padded code and bitmap cells, their final snapshots, and the actual STOP
halt. Intermediate execution-control and history messages must match
internally. Code uses the existing q+2 padded-cell convention. Initial gas
is 4,000,000,000, below 2³². Exactly 44n+8 execution gas and 13n+4 opcode
visits are required for n iterations; the three checked cases therefore
have 52/140/2,868 gas and 17/43/849 visits.

These are explicit admitted execution-resource snapshots. The gate does
not include transaction intrinsic gas, signatures, root-frame admission,
code-hash/MPT authentication, account/storage execution, or block validation.
The trace generator supports its declared opcode subset and rejects an
unsupported opcode. This is progress toward an EVM benchmark, not complete
EVM coverage or an old-RCS/new-word performance comparison.

## Complete proofs and rejecting controls

Each mode/iteration case proves and verifies the linked WordProgram. Three
additional actual proofs change an ADD result carrier, the public final
accumulator, or JUMPI's taken flag. All are produced by the prover and
rejected by the verifier; none is counted merely as an evaluator error.
Proofs include primary packing/commitment, all active chiplet protocols,
both full-E permutation lanes and the complete matrix/tiling/WHIR closing
path selected by that mode.

The runtime is frozen compiled source 81eaa7abc85080043eb1f1ec37a317918e8bba17.
Four native and four Rayon workers, the System allocator and a 24 GiB
process limit are used. No backend crate or Lean module is rebuilt by the
runner. A final metadata-writer KeyError initially occurred after all nine
Rust proof/control runs completed: this manifest names its compiled source
field differently from the previous runtime. The runner now accepts both
schemas. The retained reports, proof hashes and six unchanged streams were
validated while recovering that metadata; no Rust/protocol fix or proof
rerun was needed for this writer correction.

`gate-manifest.json` retains source/library/command/proof identities and the
recovery note. `gate-summary.json` records proof sizes and all controls.
Native binaries, full profiles and proofs remain under
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/evm-loop-fused-v1`.
Witness generation is measured separately in those raw reports. Warmed,
balanced transport comparisons on larger instances are the next step.

The retained sources are the [actual trace generator](https://github.com/morgana-gpt/zoltraak/blob/822b63a9a3c33b5fdfa01fbd81819681607b651e/benchmarks/word-chiplets/evm_loop_trace.rs#L118-L456),
[linked proof/controls](https://github.com/morgana-gpt/zoltraak/blob/822b63a9a3c33b5fdfa01fbd81819681607b651e/benchmarks/word-chiplets/evm_loop.rs#L12-L174)
and [frozen replay runner](https://github.com/morgana-gpt/zoltraak/blob/b963db59f56f90a3ca625a8849b2d9e7e2ef6e04/benchmarks/word-chiplets/evm_loop_run.py#L21-L91).
