# Zoltraak IR hierarchy

The [authenticated transaction](../IRs/Roots.md) binds the [scalar program](../IRs/Scalar.md) to initial and final state roots. [Determinism or Keccak collision](Integration/Roots.lean#L34-L51) applies even when two witnesses declare different sets of cells.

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
