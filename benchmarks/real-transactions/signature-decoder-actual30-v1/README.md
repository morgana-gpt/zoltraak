# Canonical signature recovery for the actual 30 signed transactions

The signature-only helper decodes the exact signed envelopes, requires
canonical re-encoding and protected mainnet types 0/1/2, rejects high-s and
recovers all 30 senders. Actual transaction hashes and recovered senders match
the pinned block body. No EVM execution or reference status supplies authority.

[Summary](summary.json), [execution manifest](manifest.json) and
[trusted build manifest](build-manifest.json) retain exact provenance. The
frozen executable SHA256 is
`d6e3f31157e6e61ffee71bfb7d9c8aefec2c5894a93837def915fef04807e93f`.
The existing public native-receipt checker was also built and captured
([build](native-build-manifest.json)), SHA256
`dfa8006a3f9c49321039bd47b10b44f1deaf954a1170d449bdeaa3cf7a3a6f93`.
No actual native-message proof is claimed by that build.

All attached children exited 0 and were reaped. Builds used only the existing
locked offline host-tool cache, without an RCS/prover/Lean rebuild. These are
signature/decoder gates, not transaction admission, execution or block proofs.
