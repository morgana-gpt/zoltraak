# ECRECOVER worker and guarded-source generation

The focused Lean worker compiled and exported successfully. The append-only
restricted-profile generator also passed on the pinned 855-definition Lean
catalogue. No RCS compilation, cryptographic check or proof ran in this gate.
Checked source: [owned worker](https://github.com/morgana-gpt/zoltraak/blob/6e9ec906145d8efb2500ec58b43eef2fa892c063/ZoltraakEVM/ZkEvm/Circuit/EcrecoverPrecompile.lean#L19-L64)
and [guard generator](https://github.com/morgana-gpt/zoltraak/blob/6e9ec906145d8efb2500ec58b43eef2fa892c063/tools/evm-components/restricted_shanghai_overlay.py#L24-L228).

This retains the successful pre-pruning generation as historical evidence.
It is superseded for the forthcoming cost gate: an authorized follow-up will
prune only new predicate gates unreachable from new guard outputs, preserving
all original gates and interfaces. No pruned generation has run yet.

| Result | Measured source geometry |
|---|---:|
| Original Lean definitions, original linked definitions | 855 / 897 |
| Sources with new guard outputs | 185 |
| Changed / identical canonical raw records | 368 / 487 |
| Added zero-constrained guard words | 303 |
| Added constant / XOR / AND gates | 553 / 80,094 / 88,677 |
| Worker raw input / output bits | 2,048 / 1,024 |
| Worker raw Boolean gates | 12,746 |
| Appended worker ID, after the original Rust tail | 897 |

Gate counts are not compiled RCS row counts. The generator asserts unchanged
names, input widths, old output prefixes, sends, receives, calls and logical
return arities. It appends actual predicates to `zeroOutputs`; it does not
alter ports or admit a trace through a host fork flag. The full guard positions
and original port expressions are in [guard-manifest.json](guard-manifest.json).
Another 183 raw records acquire only dangling predicate-construction gates:
their final forbidden-path predicates simplify to false and introduce no guard
output. Whether compilation removes these unused gates remains to be measured;
the total raw gate counts above include them.

The fixed fail-closed domain excludes later opcodes, CREATE/SELFDESTRUCT,
delegation, ordinary low addresses 10–17/256, and native roots. It allows child
native addresses 1–9 but installs only the bounded ECRECOVER success worker.
General Shanghai completeness, gas/refund refinement and unsupported native
outcomes remain open. The original block's host execution is not evidence that
these proof-bound constraints are satisfied.

`summary.json` pins source/export/output hashes and the exact checked geometry.
`gate-provenance.json` records the overlay-only retry command, source commit,
four-CPU affinity, 24 GiB address-space limit and terminal exit. Session 47205
and its child exited successfully and were reaped before releasing the native
slot. The 56.745-second value is source generation, not prover performance.
The initial Lean/export gate reused the existing Lean 4.36.0 dependency cache
and freshly compiled only the new worker; no full library build was performed.

To reproduce from source with dependencies built normally, run from the
ZoltraakEVM directory:

```sh
lake build ZkEvm.Circuit.EcrecoverPrecompile
lake env lean --run ExportEcrecover.lean /fresh/output/ecrecover-worker.json
```

Then, from the repository root, run the published generator over the maintained
catalogue whose SHA256 is
`7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`:

```sh
python3 tools/evm-components/restricted_shanghai_overlay.py \
  /pinned/journal-frontier-circuits.json \
  /fresh/output/restricted-shanghai.json /fresh/output/guard-manifest.json
```

Expected worker export SHA256:
`c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff`.
Expected restricted JSON SHA256:
`81068567e4e5e14179780c35ad5cae8460134515754e06d2ce26ba846edff750`.
The 446 MB generated catalogue and 433 KB worker export remain outside Git.

Next acceptance gates are actual 898-source compilation/costs, unchanged Rust
tail and receipt-tag exclusion, complete owned native/CALL/return proofs with
malformed controls, and mandatory secp verification of the emitted public
receipt. The receipt is not cryptographic authority by itself.
