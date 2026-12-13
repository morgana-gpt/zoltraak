# Zoltraak EVM contracts · v0.3

Read [the mathematical report](REPORT.md) first. The report’s relative links point to declarations in this source snapshot. GitHub and compatible source viewers support the line anchors.

## Three routes through the project

- **Implement an opcode.** Start with [TLoad](ZkEvm/TLoad.lean), [TLoadRows](ZkEvm/TLoadRows.lean) and [the bounded application theorem](Integration/Evm.lean). The fragment begins after instruction selection and ends before the interpreter advances or unwinds.
- **Change a resource.** Start with [the operation definitions](ZkEvm/Resources.lean), [the manager and independent replacement contracts](ZkEvm/Machine.lean) and [the offline instance](ZkEvm/MachineOffline.lean). The stack and memory lowerings use ordinary RAM. The storage lowering uses an undo journal.
- **Connect a reference model.** Start with [Reference.Local](ZkEvm/Reference.lean) and [Integration.message](Integration/Evm.lean). The fork-specific simulation is an explicit premise. The adapter verifies the control program linked to a private service relation.

The earlier word-level MLOAD example and the single-scope reference theorem remain as regression examples. The EVM message machine is the intended starting point for new code. The source uses abstract component relations. There is no circuit compiler, full-fork interpreter or SNARK prover in this package.

## Reproduce the checks

The default project needs Lean 4.36.0 and its standard library. From this directory run

```sh
lake build
lake env lean Tests.lean
lake env lean --run Differential.lean
```

The optional adapter uses the [pinned Zoltraak Lean tree](https://github.com/morgana-proofs/zoltraak/tree/740f7bfdf3ae18d946541d7af6b239a729f94029/lean_model). In a prepared checkout run

```sh
sh check-adapter.sh /path/to/zoltraak/lean_model
```

Or supply the path to a compiled RCSModel.AbstractPermCS and its dependencies through LEAN_PATH and invoke the script with no arguments. The script includes the application and axiom audit. The upstream checkout and compiled dependencies are external to this archive.
