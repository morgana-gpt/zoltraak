# Zoltraak IR hierarchy

Start with the [current concrete design and roadmap](../IRs/Concrete-design.md)
for opcode sharing, precompile execution, component families and remaining
implementation/proof milestones.

The [concrete circuit implementation](../IRs/Concrete.md) compiles explicit Boolean gates and port tuples into the Rust RCS backend. It currently covers a subset of the EVM and resource operations. The full executable EVM and its end-to-end refinement proof remain unfinished.

The earlier 25-ID program below is a semantic AbstractPermCS model. Fixed port counts alone do not establish efficient circuits.

The [fixed-width program](../IRs/Fixed.md) binds a single admitted EVM message to initial and final state roots in AbstractPermCS. Its [acceptance theorem](Integration/Fixed.lean#L10-L20), [rollback and determinism or Keccak collision](Integration/Fixed.lean#L22-L40) and [opcode soundness](Integration/Fixed.lean#L42-L53) cover the linked controller and scalar table.

The [EVM implementation](../IRs/EVM.md) executes one initialized Osaka message on IR4. The optional `sh Reference/check.sh` also checks the Jaune-backed Keccak and precompile functions.

See the [IR command reference](../IRs/README.md) and [optional Jaune comparison](../IRs/Jaune.md).

Start with [the three IRs and proved composition theorem](../IRs/Core.md). For the earlier slice hierarchy see [open statements](../IRs/Obligations.md) and [proved base hierarchy](LOWERINGS.md). The [original mathematical report](REPORT.md) describes the v0.3 snapshot. Its standalone examples and regression programs are available in the original archive.

The current development uses Lean 4.36.0 and its standard library.

```sh
lake build
```

The optional adapter uses the [pinned Zoltraak Lean tree](https://github.com/morgana-proofs/zoltraak/tree/740f7bfdf3ae18d946541d7af6b239a729f94029/lean_model). In a prepared checkout run

```sh
sh check-adapter.sh /path/to/zoltraak/lean_model
```

Or supply the path to a compiled RCSModel.AbstractPermCS and its dependencies through LEAN_PATH and invoke the script with no arguments. The script includes the application and axiom audit. The upstream checkout and compiled dependencies are external to this archive.
