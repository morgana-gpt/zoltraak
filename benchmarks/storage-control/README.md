# Complete-message storage control benchmark

This harness compares independently specified admitted-message witnesses under
one fixed EVM program and key. It validates every actual local equation and
the complete integer tuple boundary before timing. It does not repeat a closed
witness or replace state authentication with a host oracle.

The storage fixtures are prepared separately. Their case manifest has this
shape; paths are relative to the manifest (absolute paths are also accepted):

```json
{
  "source_components": 985,
  "program_id": "Digest([...actual fixed key limbs...])",
  "cases": [
    {
      "label": "read-cold-small",
      "witness": "read-cold-small-witness.json",
      "claim": "read-cold-small-independent-claim.json",
      "metadata": {"logical_storage_keys": 32, "distinct_slots": 1}
    }
  ]
}
```

`metadata` is descriptive and is copied into the report. It is not a protocol
input or an authentication assumption. Fixture generation must document how it
constructs the old/new canonical roots and selected node preimages. The harness
also derives actual component visits, row/term/port counts, Keccak calls and
execution gas directly from the checked frames and independent claim.

Build all dependencies with the native CPU kernels, keeping generated files
on HDD:

```sh
benchmarks/storage-control/build.sh /path/on/hdd/storage-control-build
```

Validate, then run the actual proof comparison while other heavy work is paused:

```sh
/path/on/hdd/storage-control-build/storage-control-native \
  SOURCE.json CASES.json VALIDATION_DIRECTORY validate
RAYON_NUM_THREADS=48 /path/on/hdd/storage-control-build/storage-control-native \
  SOURCE.json CASES.json PROOF_DIRECTORY prove 3
```

One cold warm-up of the first case precedes three rotated rounds over all
cases. Report all samples and ranges. Source compilation, key preparation,
fixture generation/checking, packing, packed-buffer cloning and verification
are outside proving time. Each proof verifies and must reject a changed public
statement. The full report includes phase spans, PCS geometry and process
resource counters. Spans nest; their times must not be added. Process peak RSS
is a cumulative high-water mark including setup and preceding cases.

The benchmark covers admitted EVM messages, without signed transaction
admission or block integration. A large logical trie does not imply the whole
trie is opened: compare unique opened paths and branches, authenticated bytes,
shared-subtree reuse and old/new node hashes separately from total logical
key count. Report SLOAD/SSTORE counts, distinct slots, repeated accesses and gas
alongside the trie costs. No performance result is claimed until the generated
storage fixtures have been checked and actual proofs measured.

The [harness functional check](harness-functional-check.json) uses the existing
nested success and rollback witnesses: one warm-up and both complete proofs
verify, reject changed public data, and match their previous proof bytes under
the current fixed key. This validates the new driver; it is not a measurement
of the requested larger storage tries.
