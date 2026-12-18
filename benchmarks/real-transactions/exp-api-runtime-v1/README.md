# Additive EXP recipe API with unchanged fixed proving key

Only the existing EXP job's serialization and one public message-recipe
operation were added to the RCS library. Arithmetic relations, source
components, compiler and prover code are unchanged. The strict build admits
exactly those two source-file changes among 217 files and reuses 91 frozen
dependencies. Actual compiler version/cfg probes match the parent logs.

The RCS-only build and all three attached children pass and are reaped.
[Build provenance](runtime-manifest.json) is immutable, SHA256
`7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9`.
Its build-time key-equivalence flag remains pending because that build alone
does not verify a proof.

The subsequent [independent compatibility gate](compatibility-manifest.json),
SHA256 `0e8efdaec6375d553ceeeaef988569cd7c8412ccb858375bc45c5f7e82c3ecb5`,
compiles the unchanged guarded verifier against the new library. It obtains
the exact fixed key digest, verifies the exact prior old-library 0+1 proof,
reconstructs the identical canonical statement and rejects changed public gas.
[Actual result](verification.json). Both children exited 0 and were reaped.

The current witness frontend requires the exact new runtime explicitly. Old
runtime witnesses can be retained under the same fixed source/worker/key with
hash-checked provenance; the aggregate producer still validates every frame.
No secondary tiling, new proof protocol or measured performance gain is claimed.
Actual general-EXP execution remains a later message-generation gate.
