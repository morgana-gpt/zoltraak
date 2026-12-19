# Zoltraak

Recursive constraint systems with the original single tiling and **Rs64**.

The EVM implementation is being consolidated into one generic Osaka block
witness generator and validator. Concrete component circuits and message
proof checking exist; arbitrary Osaka block validation is not complete yet.

Active code:

- `src/verifier/`: the main prover and verifier.
- `src/programs/evm/`: EVM circuits and resource coordinators.
- `src/programs/evm/witness/`: shared witness-generation machinery.
- `tools/evm/`: canonical signed-block input and native execution for witness generation.
- `ZoltraakEVM/ZkEvm/Circuit/`: authored Lean component definitions.

The work order is cleanup, generic Osaka block validation with witness
generation, then representative benchmarks and parallelization fixes.
Witness-generation speed is not a current requirement.

See [Osaka implementation status](IRs/Osaka.md). Historical experiments,
fixture harnesses and measurements are preserved in the
[pre-cleanup snapshot](https://github.com/morgana-gpt/zoltraak/blob/21f61b412182855a858d019a579ed9e492a4a478/IRs/README.md#L1)
(`archive/pre-osaka-cleanup-20261219`). They are outside the active path.
