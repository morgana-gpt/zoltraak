# One guarded Rs64 proof of consecutive actual message cuts 0 and 1

The actual saved raw recipes for historical transactions 0 and 1 regenerate
under the corrected guarded source and pass complete local and public
resource closure. Their independent indexed claims are checked before proof
construction. One original-single-tiling Rs64 proof verifies both cuts;
changing the second public unused-gas value rejects the same proof.

The global allocator is 1→295→532. Its middle endpoint cancels privately;
there is one entry. The source has 898 definitions (the original 897 plus
one ECRECOVER worker), the typed bridge has 912, and the unused worker has
zero visits. The actual aggregate contains 42,584 source visits and
1,656,970 source witness words. The accepted proof is 260,513 bytes, SHA256
`75857894b34207640e02f5e19812e1af9bef2374d7ea52aeedba7d2b12032c4c`.

[Report](report.json), [manifest](manifest.json) and
[source overlay provenance](source-overlay.json) retain the exact claims,
counts, hashes, key identity, commands and run records. The bounded controller
used four workers with a combined 24 GiB address-space cap; both children
exited 0 and were reaped. Peak child RSS was 3,980,696 KiB. The single
correctness gate is not a performance benchmark.

The raw gate/output/ABI prefix audit and unchanged 42-component Rust tail
pass under corrected base SHA256
`1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421`.
The reviewed guarded JSON is
`b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322`.
Physical frames are newly generated; no saved physical witness is padded or
reinterpreted. The large source/witness/header/proof files remain in the
external artifact directory recorded in the manifest.

This proves the two admitted Pᵢ→Qᵢ message cuts. It does not verify the fee or
prepayment transition between them, signed transactions, full block coverage
or Osaka block validity. The benchmark retains its restricted historical
Shanghai domain; the base execution RCS target remains Osaka.
