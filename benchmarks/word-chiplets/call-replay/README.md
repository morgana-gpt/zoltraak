# Frozen empty-code and one-hop CALL replay

These are the exact Lean exporters, Python fixture generators and Rust
proof drivers used by the two published gates. Their original source hashes
are recorded in `frozen-gate.json`. The complete fixture dependency chain
starts with the hand-authored entry generator; it needs no private fixture
JSON or generated circuit export. Generated fixtures, proofs and binaries
are intentionally outside Git.

`replay.py` materializes only needed Lean modules from the pinned published
source commit, with the historically used copy-terminal module pinned separately
to fae54e67ef897bc8b55a2173931108c9774ec3e4. It compiles in dependency order, exports the direct source
catalogues and regenerates all eight fixture stages. It checks every export,
fixture and copy-terminal hash against the recorded gate before proving.
This pins the four-body delegation catalogue even if the current checkout
adds later outcomes. No checkout/worktree history is changed.

The Rust proof code uses the exact frozen runtime from published source
442d7761241e93eb90d8d7f5e613bb7a9f7bec68. Its rlib hash and source provenance
are recorded in `frozen-gate.json`; the binary is not checked into Git.
The original server defaults can be overridden using `--lean`, `--runtime`
and `--deps`. A source rebuild of that runtime needs its pinned Cargo
resolution and compiler/build profile to reproduce the exact binary hash.
This script intentionally does not substitute an unverified rebuilt rlib.

Run from a clone containing the published commits, with Lean 4.36.0 and the
frozen native artifact/dependencies available:

```sh
python benchmarks/word-chiplets/call-replay/replay.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/call-replay-from-git
```

`--prepare-only` regenerates and checks all source/fixture hashes without
running native proofs. Both modes compile only the needed Lean leaves and
create generated output below the chosen directory. The three proof drivers
reproduce twelve empty-code proofs, eight retained nonempty-depth proofs and
ten one-hop proofs, plus 43 freshly constructed false-proof rejections and
the original source guards. The gate is a correctness replay, not a timed
benchmark or signed transaction/block proof.

The original drivers contain a server-specific absolute copy-engine path.
Their published bytes are preserved exactly. The replay makes working
copies whose only edit replaces that path with two terminal source records
exported from the pinned Git commit and checked against the recorded hashes.
It neither changes a source predicate nor requires the old generated
113-body engine JSON. Code hashing still has explicit request/completion
endpoints; these gates do not implement or authenticate the accelerator,
account roots, root admission or settlement.

The two later warm-native and delegated-access OOG bodies have their exact
exporter, generator, Rust driver and metadata in this directory as well.
They use the same foundational fixture chain, then compile only the outcome
leaf from c14b878d1fcebb6b9b3d747a8a9827c08556ee6a:

```sh
python benchmarks/word-chiplets/call-replay/replay-outcomes.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/call-replay-from-git
```

This command regenerates and checks the frozen baseline inputs without
replaying its 30 proofs, then checks the outcome export/fixture hashes and
runs the nine additional complete proofs, twelve false-proof controls and
60 source guards. Warm-set/account/root authority and the enclosing OOG
rollback remain external. `--prepare-only` checks only regeneration/hashes.
