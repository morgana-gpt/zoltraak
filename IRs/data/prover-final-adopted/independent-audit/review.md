# Final adopted-source audit

PASS. This is a read-only source, saved-JSON and file-hash audit. No source/Git
edit, build, oracle, key setup, proof generation or cryptographic verification
was performed by the auditor. Acceptance/negative decisions are retained
execution results, not fresh verifier calls by this audit.

The adopted [tables/layer slice](https://github.com/morgana-gpt/zoltraak/blob/2a06296d689ffed7d0a67c21280786a73e9f8431/src/verifier/prover/tables.rs#L225-L263)
is byte-for-byte the reviewed f5a0db850380963e807107a6d73152caa1002ab4 payload.
All seven other algorithm/oracle files and the maintained CLI source are
byte-identical to 1bb30176777c0132a928adb5bb238407be60c51b. The complete source
diff in those paths is exactly tables.rs and layer.rs. preflight.json records
all ten pinned file comparisons; no new protocol/program/parameter change was
introduced by adoption.

The frozen build manifest, all twelve build/source-snapshot file records and
runtime fingerprint match the retained files. Runtime fingerprint metadata is
also identical to the prior 1bb build; actual library/binary hashes identify
the changed implementation. The serialized key/statement boundary remains the
same 985-source/998-total component program.

The maintained CLI has saved acceptance and separate independent-claim
verification acceptance. Its public statement is reconstructed independently
from the genuine typed claim and original source-frame counts; count metadata
matches exactly. Proof, header and statement equal the prior CLI artifacts.
Proof SHA256 is 4606a26707ba7a4beb254a51d20c8aab56495fda5e3b6c4aeeabdc938e1261ad.

CLI proving is 197.104 ms, including 58.446 ms scatter/maps and 120 component
preparations. These are timed proving phases: source preparation is 5,309.627 ms,
key preparation 20,132.985 ms, and inclusive prepare 20,257.779 ms. Own-process
verification is 224.645 ms; separate verification is 210.801 ms, excluding its
process's source/key preparation. No all-in process-latency claim follows.

The new large panel has 13 unique generation records: one cold one-copy warmup
and three rotated measurements at 512/1024/1536/2048 copies. All 13 report
acceptance/changed-coordinate rejection. Every proof matches the corresponding
old 1bb proof by bytes/hash. Four header and four full statement families match
by SHA256. Source counts are independently multiplied from the one-copy typed
statement, keeping the entry anchor singleton; saved validation counters and
PCS geometry/lane metadata agree. Full repeated public files are compared to
the old typed artifacts, not freshly rebuilt through a new compiled key.

| Copies | Old median ms | Adopted median ms | Adopted range ms | Change |
| ---: | ---: | ---: | ---: | ---: |
| 512 | 711.344 | 750.907 | 742.056–869.819 | +5.56% |
| 1024 | 1321.193 | 1346.419 | 1312.909–1446.117 | +1.91% |
| 1536 | 2109.950 | 2064.318 | 1962.780–2098.169 | −2.16% |
| 2048 | 2743.195 | 2711.982 | 2705.523–2721.752 | −1.14% |

Warm effects in this separate cohort are mixed. No causal or uniform warm
speedup is claimed. The final medians' 1×/2×/3×/4× relative times are
1/1.793/2.749/3.612, as independently recomputed from the retained medians.
Three samples supply descriptive ranges, not confidence bounds. Reset closed
PermCS repetition is not a block, transaction batch or one larger EVM message.

The command/environment preserve the explicit parallel mode, 24 GiB address
space cap and minimum-memory check. All report/key/profile/source dimensions
match old 1bb. The draft final report and summary are numerically consistent
with this audit. Prefer explicit "proving phase" in the opening 197.1 ms claim
and retain the source/key/verification exclusions.

audit.json, proof-files.csv, artifact-files.csv, runs.csv and summary.csv retain
the exact checks and hashes. Header checks cover count-derived widths,
membership/alignment and PCS metadata, not a fresh compiled-key validation.
The negative is the existing public tag89→88 check, not a separate semantic
root/output mutation. No further source repair or measurement is requested.
