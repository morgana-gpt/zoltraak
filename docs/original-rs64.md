Original optimized prover: 942443b. Clean import base: 4bfb3e4 (same prover plus profiling).

```sh
git fetch https://github.com/morgana-gpt/zoltraak.git evm-rs64-cherry-pick
git switch -c original-rs64 4bfb3e4
git cherry-pick 7e3c22a 4119a42 2c8f6fe b5ae0f5
```

7e3c22a adds Rs64; 4119a42 integrates recursion/Keccak; the last two fix compatibility.

Original tiling; no chiplets/second tiling. Add tuning:
```sh
git fetch https://github.com/morgana-proofs/zoltraak.git master
git cherry-pick 692c4e0 45ab6a2
```
Manual merge: adapt cubic.rs/layer.rs, preserving this fork's packed-Boolean/sparse optimizations; use git cherry-pick --continue. Optional GFNI: --features rs64-gfni (CPU checked).

Patch the result:
1. src/verifier/shape.rs: set Profile::default().boolean to BooleanBackend::Rs64.
2. Cargo.toml: remove the .local/witness dev-dependency; change zoltraak-witness/fast-field to zoltraak-witness-runtime/fast-field.
3. RUSTFLAGS='-Ctarget-cpu=native' cargo build --release --lib. Rebuild keys; XMSS fixture tests need generated code.

Chiplet DSL: 21f61b4, src/dsl/word.rs, feature word-chiplets (named words, chiplet operations and witness generation).
