# Byte-identical skewed frontier diagnostic

The extra ring frontier is dominated by its first binding, not map construction. In one complete skewed ADD/AND staged proof, its 55.94 ms decomposes as follows:

| Scope | Time |
|---|---:|
| First packed response | 9.00 ms |
| First binding | 35.05 ms |
| Later 17 quadratic rounds | 8.80 ms |
| Public grouping / port preparation / terminal batching | <0.01 ms |

Inside the first binding:

| Scope | Time |
|---|---:|
| Repeated equality-prefix construction | 13.24 ms |
| Serial updated-map application to weights | 14.48 ms |
| Weight allocation/initialization | 5.75 ms |
| Data folding/materialization | 1.44 ms |
| Updated map basis images / nibble tables | 0.067 / 0.009 ms |

The first response's paired slice projections take 8.95 ms. Later responses take 2.32 ms and later binds 6.44 ms. Nested scopes overlap; the listed first-bind children must not be added to the inclusive 35.05 ms. Approximately 3 ms of the whole frontier includes table destruction and unspanned wrapper work. This is a single diagnostic, not warmed medians or an optimization speedup. The complete traced proof takes 242.21 ms.

The runtime is based exactly on the accepted combined source `7780152c65e3ca9e463449ac5ff0710b1a0b9e7c`, with only prover tracing spans added in compiled source `32f0020`. No equation, operation order, message, challenge, verifier or key changes. It preserves the packed-first-binding and global zero-prefix behavior.

Twenty short and four large staged streams and two legacy anchors remain identical. The exact skewed staged and direct streams also match their retained proofs, three generated wrong-result/nonce proofs reject, and two trailing controls reject. The existing staged suite's 80 malformed/trailing and four generated false proofs reject. No compile or proof control failed. The initial runner invocation lacked its parent artifact directory; the directory was created before compilation/execution.

The bounded next candidate is exact shared-point/shared-length caching of equality prefixes across the three AND and five ADD ports, and parallel application of each independent updated map in disjoint weight blocks. Input scales and maps remain separate. Prefix storage must remain bounded, and zero/odd-prefix behavior and complete polynomial streams must be retained. This is supported as a target by the measured 13.24 +14.48 ms scopes; no benefit is claimed before a separate comparison.

System allocator, observed four native/four Rayon workers, unchanged security/rate/grinding, and a 24 GiB address-space cap. Peak RSS of the combined diagnostic/control process is 311,992 KiB. [diagnostic.json](diagnostic.json) contains the complete inclusive/exclusive span paths and capacities; [diagnostic-manifest.json](diagnostic-manifest.json) freezes exact commands, library/anchor/proof hashes. [retained-manifest.json](retained-manifest.json) and [runtime-manifest.json](runtime-manifest.json) preserve the build/runtime provenance. Local artifacts are `/home/codex/work/evm-message-proof-artifacts/word-chiplets/frontier-profile-v1`; binaries and proofs are not committed.
