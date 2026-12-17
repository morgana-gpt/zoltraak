# Authenticated SLOAD/SSTORE storage-trie controls

These twelve complete admitted-message fixtures measure storage access and
Merkle Patricia trie authentication under one fixed current EVM program/key.
All 37 actual proofs verify. The three measured proofs for each case are
byte-identical, and the cold warm-up matches its case. No RCS catalogue,
opcode, parameter or verifier change is part of this benchmark.

**The account trie contains exactly two fixed accounts.** Storage tries grow
from 32 to 4,096 populated keys; this is a storage-depth/subtree control, not
an account-trie depth benchmark. The larger storage trie is genuinely built
and committed; its untouched subtrees remain authenticated by their hashes.

## Workload and independent claims

Caller 456 makes a zero-value ordinary call to contract 777 with 1,000,000 gas,
empty calldata and initially cold storage slots. Caller/target nonces are 1;
balances are 1,000/100. Every raw storage key from 0 through N−1 initially has
value 5. The selected key is 7, or the eight distinct keys 7 through 14.

Each size has six recipes: one SLOAD, eight SLOADs of the same slot, eight
SLOADs of distinct slots, and the corresponding SSTORE cases. Repeated writes
alternate 9 and 11; every write changes the current value and both values
differ from the original 5. The distinct writes set each selected slot to 9.
SSTORE recipes append a separate warm SLOAD to check the final value. Every
recipe stores the final value in one RAM word and returns its 32-byte encoding.
There are no logs, and the refund delta is zero.

The main SLOAD charges are 2,100 / 2,800 / 16,800 gas. Main SSTORE charges are
5,000 / 5,700 / 40,000, followed by the 100-gas warm output check. The complete
charges below also include PUSH, POP where used, MSTORE and its immediate
one-word memory growth. They are runtime opcode gas from the admitted-message
budget; signed transaction admission, intrinsic charges and fees are outside
this boundary.

The generator builds canonical RLP account values and secure tries with
independent Python libraries: storage keys are Keccak of the 32-byte raw slot,
and account keys are Keccak of the 20-byte address. Public old/new roots,
output/hash, gas and refund are fixed from those recipes and states before
checking the generated execution. The source file records the exact root
construction; [claims](claims/) and [compact plans](plans/) are retained.
[Package versions](generation-environment.json) are Python 3.14.4, trie 4.0.0,
rlp 5.0.0, eth-hash 0.8.0 and pycryptodome 3.24.1.

## Actual authentication and resource closure

Every fixture uses real code scanning/hashing and retained code manifests,
root frame entry, actual opcode components, chronological storage/original/
warmth histories, journal entries, settlement, public output hashing, and
paired account/storage traversal. Scratch, node, cache and journal histories
close against their actual final timestamps. Only normalized public message,
environment/set/history packets, old/new roots and the allocator enter; only
the public result and final allocator leave. There are no unfinished private
KV, trie-work or parser facts in the external boundary.

Every access is present in the VM resource history. One paired traversal binds
its original/final endpoints, so repeated access to one slot reuses the same
authenticated subtree. The two storage tries have 14 branches and 32 leaves,
and 1,418 branches, 55 extensions and 4,096 leaves, respectively. Actual parsed
views, not the supplied pool size or summed per-key proof lengths, are the
primary opened-work count. View IDs are joined to actual Work81/parser76
packets for role, owner, depth and old/new/shared side.

| Storage operation group | Actual storage views, 32 → 4,096 | Hashed RLP bytes, 32 → 4,096 | Storage-node Keccak permutations |
| --- | ---: | ---: | ---: |
| One/repeated SLOAD | 3 → 5 | 586 → 1,553 | 6 → 14 |
| Eight distinct SLOADs | 18 → 28 | 1,653 → 7,804 | 22 → 69 |
| One/repeated SSTORE | 6 → 10 | 1,172 → 3,106 | 12 → 28 |
| Eight distinct SSTOREs | 36 → 56 | 3,306 → 15,608 | 44 → 138 |

Writes count both old and new views. Account-node hashing stays at two
permutations for reads and four for writes. Every case reconciles actual global
Keccak visits as account-node blocks + storage-node blocks + distinct selected
slots + 3. The final three are one account-key hash, one code hash and one
output hash; every code/output slice fits one Keccak block. Journal warmth/value
entry counts are 1/0, 1/0, 8/0 for reads and 1/1, 1/8, 8/8 for writes.

## Actual proving times

The frozen [73870a7 harness](https://github.com/morgana-gpt/zoltraak/blob/73870a75ed506d76e104d8141cb7045d5756cd7c/benchmarks/storage-control/README.md#L7-L55)
uses 985 source components plus 13 fixed boundary components, one key,
Ordinary Boolean profile, protocol 14 and native CPU kernels. The coordinator
ran one cold warm-up and three rotated rounds over all twelve cases while
other heavy work was paused. Times are milliseconds, shown as median and the
full three-sample range; no sample was discarded.

| Main operation | Pattern | Complete gas | 32 keys: ms [range] | 4,096 keys: ms [range] | Global Keccak visits |
| --- | --- | ---: | ---: | ---: | ---: |
| SLOAD | one access | 2,118 | 179.755 [178.854–186.640] | 190.349 [190.043–190.578] | 12 → 20 |
| SLOAD | eight, same slot | 2,853 | 185.760 [184.318–193.183] | 188.702 [187.216–194.220] | 12 → 20 |
| SLOAD | eight distinct slots | 16,853 | 201.261 [199.672–205.008] | 213.321 [212.330–224.360] | 35 → 82 |
| SSTORE | one access | 5,124 | 197.118 [195.049–201.288] | 208.215 [199.579–210.251] | 20 → 36 |
| SSTORE | eight, same slot | 5,866 | 206.534 [205.460–214.077] | 209.698 [206.210–212.500] | 20 → 36 |
| SSTORE | eight distinct slots | 40,166 | 219.271 [218.701–223.754] | 242.431 [237.902–252.641] | 59 → 153 |

Source compilation took 5.232 s and shared key preparation 19.390 s. Fixture
construction/validation, packing, packed-buffer cloning and verification are
outside proving time. The separate cold warm-up was 1,040.756 ms and is
excluded from the table. Process peak RSS was 3,298,832 KiB, a cumulative
high-water mark including setup and preceding cases, not a per-case peak.

These timings retain important floors. All cases have at most 153 native
Keccak calls and use one physical 256-call block: paired-round medians remain
about 10.5 ms (10.452–11.103 ms across cases). Matrix-contraction medians are
101.142–109.303 ms under this fixed key. The common quadratic stage for eight
distinct writes grows from 52.883 to 71.267 ms. All PCS domains remain at the
log-16 minimum except the 4,096-key/eight-distinct-SSTORE case, which reaches
log 17. Its total-time difference therefore includes that domain change.
These are modest deterministic controls on one machine/key, not asymptotic or
per-hash throughput estimates. Ethereum gas is also not a uniform unit of
constraint work: cold, warm and dirty storage transitions have different gas
prices. This small-control study makes no milliseconds-per-gas speed claim
against the earlier nested-call workload. A matched-gas bulk comparison is a
separate experiment, with its own closed-repetition scope and measurements.

The existing harness negative check flips the first public packet tag from
89 to 88 and rejects all 37 proofs under that changed statement. It does not
separately mutate a semantic storage root or output; the
[exact source](https://github.com/morgana-gpt/zoltraak/blob/73870a75ed506d76e104d8141cb7045d5756cd7c/benchmarks/storage-control/storage_control.rs#L208-L216)
defines that scope.

## Reproduction and provenance

The preparation tools are [the generator](../generate_storage_access.py),
[resource-history advice](../storage_fixture_trace.py) and the small
[maintained-API runner](../storage_fixture_runner.rs). The runner only supplies
explicit advice and executes existing witness APIs; acceptance is the existing
MessagePlan matrix/permutation check. It expands packed hot controls for advice
display only; actual frames retain the current packed transport.

The exact native link invocation is recorded in
[runner-build-command.json](runner-build-command.json); adapt its checkout and
library paths when rebuilding. Generate all recipes and actual witnesses on
HDD with the pinned Python environment:

```sh
/path/to/python benchmarks/evm/generate_storage_access.py   --source SOURCE.json --runner /path/on/hdd/fixture-runner   --output /absolute/path/on/hdd/storage-access-controls
```

Use the published harness's build instructions, then validate and prove the
same manifest under one key while other heavy work is paused:

```sh
/path/on/hdd/storage-control-native SOURCE.json CASES.json VALIDATION_DIR validate
/path/on/hdd/storage-control-native SOURCE.json CASES.json PROOF_DIR prove 3
```

[The retained manifest](retained-manifest.json) uses machine-local witness and
claim paths. Regeneration emits a new manifest at the requested output path.
Actual witness frames and proofs remain on HDD. Published compact recipe JSON
is semantically equal to the original pretty-printed plan; [recipes.json](recipes.json)
records both hashes, and the independent claims are exact copies.

The [complete measured report](measured-report.json) retains all samples,
spans, resource counters, validation and metadata. [Summary](measured-summary.json)
and [all 37 proof hashes](proof-hashes.json) support the table. The
[frozen provenance](frozen-provenance.json) records 69 input hashes/sizes,
including the full source JSON, witnesses and exact harness executable; every
one remains unchanged after measurement. Its `no_proofs_generated` marker
refers to fixture preparation, before the later coordinator-run proofs.

The [independent artifact audit](independent-audit/audit-memo.md) checks those
69 files, nine build entries, every proof hash, and reconstructs all twelve
public boundaries and full statements from separate typed claims and frame
counts. It invokes no key setup, prover or verifier: cryptographic acceptance
is the retained harness result. Its conditional header replay does not claim
an independent reconstruction of the compiled key. The memo's provisional
publication-status note is superseded by the verified harness permalink above.
