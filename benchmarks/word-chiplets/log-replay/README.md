The source adds LOG0–LOG4 as four pooled word64 bodies. The ordinary paths
are empty data, nonempty data within paid memory, and nonempty data that
grows memory. One shared pessimistic body handles stack/static/gas/memory
failure and a completed LOG followed by an undefined successor. It performs
the real effect before the latter shared fault. There is no body per topic
count or failing successor byte. Existing 415 catalogue entries stay in their
old order; four LOG entries are appended by ExportWordDsl.

Every EVM word remains four 64-bit limbs. The opcode determines 0–4 topics;
the actual stack supplies offset, length and the active topics. Empty data
does not read the irrelevant offset. Stack/gas admission precedes the cold
0x102 read, and a static context fails before reading data or topics. A
successful LOG pays 375 + 375 × topics + 8 × bytes, then the exact existing
memory cost increment C(new) − C(old), where C(w) = 3w + floor(w²/512).
Nonempty success checks complete offset/length bounds before their scalar
use. The rare path quotes full 256-bit operands; low candidates cannot
authorize an oversized success. Gas is below 2³², paid extent below 2²¹.

The emitter is cold 0x102's storage/context address, including inherited
DELEGATECALL context. The same cold payload supplies the conditional static
flag and transaction scope. Authenticating this scope to a transaction or
header remains the root issuer's responsibility.

The count history is `[1,17,run,0,0,scope,0,0,0,0,time,count,0,0,0]`.
It is shared by every frame with the same run/scope. Each performed LOG
increments the count and appends one coupled kind-17 undo entry using the
actual owned head21 and cleared RAM8/9/10 triple. Existing journal rollback
restores the count. It does not erase snapshots: the restored count excludes
discarded events, and later LOGs overwrite their old metadata histories.

Namespace21 is already admitted by ResourceDeclarations. At index
6 × old_count + cell, owner=run, the six cells mean:

| Cell | Four 64-bit limbs |
| --- | --- |
| 0 | emitter low64, middle64, high32, zero |
| 1 | snapshot owner, byte length, topic count, zero |
| 2 | first topic, or four literal zeros |
| 3 | second topic, or four literal zeros |
| 4 | third topic, or four literal zeros |
| 5 | fourth topic, or four literal zeros |

All six actual old metadata rows must have one common prior timestamp;
their replacements have the opcode timestamp. Old values are read exactly,
including overwritten metadata after rollback. Missing metadata is not zero
advice. The count and metadata are bounded explicitly; the index calculation
uses integer shifts/addition, with no field-shift reduction.

Nonempty performed LOG consumes actual allocator27, advances it once, and
emits the actual namespace0 snapshot declaration demand5. It sends a forward
CopyProtocol request17 from the current frame RAM to that fresh owner at
destination zero, plus saved control7. Existing CopyResources consumes the
request, emits completion6, and restores the saved control. Empty and failed
paths still issue/complete a canonical zero-byte job, with zero inactive
source/target coordinates and no RAM history. Failure saves fault65536 and
zero gas; completed-next-fault retains the actual count/metadata effect.

`word_log_witness.rs` is a disjoint driver module, not a CLI or a verifier.
Its `prepare` returns either a missing-resource frontier or actual generated
LOG and memory-helper frames, checked call results, resource updates and the
emitted packets. It derives the conformation from the actual hot control and
current histories, without an old Boolean circuit or a generic solver.
`required_copy_resources` exposes the exact active RAM keys within a caller
bound. After real demand5 declarations supply the destination histories,
`complete_copy` runs the existing CopyResources sources and audits every
uncancelled resource read, advancing local histories and checking complete
packet closure before returning the actual restored control. Copy step/word
bounds fail closed. Inactive second-window advice cancels exactly; it is
never installed as a history. The callback is read-only; callers apply the
returned actual transitions to their own ledger/recipe.

The helper does not issue initial count, journal, frame-context or scratch
authority. In particular, current KvDeclarations has no kind-17 provider;
the real count initializer/finalizer and root log/public-output consumer
remain integration work. It requires the actual count history instead of
defaulting it. Journal head/triple declarations and metadata scratch demands
must likewise come from their real owners. Fresh allocator semantics and
the snapshot declaration's final-time bound must be discharged globally.

Source-only checkpoint: neither Lean, export, compiler layout, Rust helper,
functional witness nor proof gates have run. The focused exporter is
`export-log.lean`; after the serialized root gate prepares its verified Lean
module cache, the source export command is:

```sh
LEAN_PATH="$GATE_OLEAN" "$LEAN" --run \
  benchmarks/word-chiplets/log-replay/export-log.lean "$HDD/log-sources.json"
```

The full catalogue exporter appends the same four sources. A future gate
must compare all prior 415 source/layout/image records, exercise LOG0–LOG4,
memory/static/stack/gas failures, empty/unaligned copies, rollback count reuse
and completed-next-fault, then run actual complete proofs and rejecting
forged history/count/metadata/copy receipts. No such result is claimed here.
