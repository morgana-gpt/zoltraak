# Complete actual message with cold accesses and value transfers

Transaction 1 of the historical block pilot now closes all 7,432 opcode steps.
Its actual execution includes cold account/storage accesses, CALL memory
growth, nonempty value-transfer entry, 23 nonempty child calls/returns, one
empty-code value transfer and a 64-byte root RETURN. All borrowed output bytes
match genuine generated RAM. The witness has 21,522 component visits across
209 active definitions and no private endpoints.

The initial allocator 295 continues transaction 0; the actual final allocator
is 532. All resource initializations come from existing declaration/auxiliary
kernels. The public warmset is unchanged. The ordinary empty-code path uses
the freshly exported resolver correction, without inventing an empty-property
anchor. CALL growth is bound to the actual certified memory helper's output,
and all gas/undo updates remain constrained by existing source kernels.

This gate compiles and exercises the immutable gather-template cache. Dynamic
solver bindings, history lookups, equations and pure replies remain fresh.
No performance improvement is claimed from this functional run.

Full local constraints and the typed public/permutation MessageClaim boundary
pass under source hash
`1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421`.
This is a complete admitted-message witness, without a newly generated proof,
signed-transaction accounting, Osaka block validation or full-block claim.

[Summary](summary.json), [claim](claim.json) and [manifest](manifest.json)
record exact provenance and hashes. The attached four-worker, 24 GiB gate
exited 0 and was reaped; large frames/recipe remain in the external HDD
directory recorded there. Reproduce with the indexed runner, index 1, initial
owner 295, reviewed source-export manifest, exact transaction-1 provider data
and `--require-closed-message`.
