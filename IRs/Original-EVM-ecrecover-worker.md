# Owned ECRECOVER worker and restricted Shanghai overlap key

The fresh Lean worker/export, pruned restricted catalogue, full compiled source
correspondence and conditional local native-fragment gate have passed. The
outer public-receipt checker accepted both generated actual-byte receipts and
rejected a locally valid forged-output array. No worker/message/block IOP
proof has run in this gate. The fixed profile remains a fail-closed Shanghai
overlap domain with the gas/refinement obligations listed below. It imports
the typed native/batch boundary at
`8e58a09d745e0f9d90fac107f077f436398b2359`; secp256k1 stays a mandatory
deterministic outer check rather than an IOP relation.

## One owned success body

`ZoltraakEVM/ZkEvm/Circuit/EcrecoverPrecompile.lean` defines one
`native_ecrecover_success_aligned128_v1` body and `ExportEcrecover.lean` exports it
separately. The actual calls in transactions 16 and 22 use STATICCALL to address
1, gas 3,000, offset 0 and 128 bytes, followed by a successful 32-byte result.
Their exact raw inputs/outputs are published in
[native-receipts.json](https://github.com/morgana-gpt/zoltraak/blob/e51606a717b317b4010cdf715056219996cf5110/benchmarks/real-transactions/rsp-host-deltas-v1/native-receipts.json#L1-L32).

The checked worker domain is deliberately bounded: child native control 30,
address 1, namespace-0 suspended-parent input, byte offset divisible by 32,
offset + 128 < 2²⁶, gas in [3,000, 2³²), strict history clocks and no clock wrap.
Unaligned or other-length input, invalid-signature empty output, OOG and root
immutable-input native entry remain unsupported. No zero padding/truncation or
arbitrary success flag admits those cases.

The 32 scalar input positions are:

| Positions | Values |
|---|---|
| 0–5 | run, child, start clock, incoming gas, source owner, aligned byte offset |
| 6–7 | Previous child cold-descriptor and output-RAM timestamps |
| 8–23 | Four input words in byte order, each represented by four LE64 limbs of its BE integer |
| 24–27 | Previous timestamps of the four actual source RAM words |
| 28–31 | Output word limbs, with the high twelve bytes constrained to zero |

The worker consumes actual native control and the child cold 0x100 descriptor,
reads the four parent RAM words, and advances their genuine histories to the
start clock. It writes the result into a literal-zero child RAM word at index
0, so the result remains stable after the parent resumes. It emits ordinary
successful halt 16 at end clock = start clock + 1, return view child/offset 0/
length 32, and remaining gas = incoming gas − 3,000. Parent frame return and
output-prefix copying use their existing bodies; no new continuation channel
or private halt authority is introduced.

The emitted 32-word `NativeReceiptV1` is exactly:

```text
[0x4e41544956453031, 1, run, child, start_clock, end_clock, 1,
 gas_in, gas_out, 128, 32, 1] ++ input_words16 ++ output_words4
```

The tag reservation is subject to the typed bridge's actual prepared-port
fixed-bit collision audit. It is not justified merely by a source-string
search. The Rust coordinator `programs::evm::ecrecover` executes the real kernel,
validates local relations and closes the exact owned fragment boundary, while
reporting one pending outer native check. Its job cannot inject a private
native result into a complete message boundary. The typed outer checker must
accept valid high-s ECRECOVER, even though signed-transaction admission rejects
high-s; output must equal the actual recovered address.

## Preserve the 897 original component IDs

Concatenating the new Lean worker into the original 855-definition JSON would
move all 42 linked Rust component IDs. The new narrow compiler entrypoint
`circuit::compile_with_appended_workers` instead compiles the entire historical
table first, then appends this noncallable resource worker at physical ID 897.
Appended workers cannot introduce pure exports or additional pure calls. The
existing `compile` path still passes an empty extension. Every original
component name, call target and ID is preserved; the backend and arithmetic
relations are unchanged.

## Real constraints for a fixed overlap domain

`tools/evm-components/restricted_shanghai_overlay.py` is a deterministic
append-only netlist overlay for the exact maintained JSON, SHA256
`7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`.
The adjacent `restricted-shanghai-guard-spec.json` states the guard locations
and policy before generation. It adds Boolean predicates to `zeroOutputs`,
not an execution-time host fork flag or a private count assumption.

The overlay examines both sides of every actual port, including selected tags:

| Protocol | Appended constraint |
|---|---|
| Control 2 | Full dispatch is constrained to a byte or shared fault 65,536; low-byte dispatch cannot be CLZ, blob getters, transient storage, MCOPY, CREATE/CREATE2 or SELFDESTRUCT; PUSH0 remains allowed |
| Native control 30 | The complete 160-bit address is exactly 1 through 9 |
| Prepared CALL 28 / root stage 91 | Exclude full ordinary target addresses 10 through 17 and 256, so the old classifier agrees with Shanghai on this admitted subset |
| Delegation 31 | No packet can be emitted or consumed |
| Root authorization 89 / stage 91 | Kind is CALL and root original-native flag is zero, with only direct root stages 0, 2, 7, 8 and 10; delegation/creation/native-root paths contradict a zero guard |
| KV history namespace 22, keys 0/1 | Every actual created/destroyed payload is zero, including rollback and terminal histories |
| Explicit CREATE/SELFDESTRUCT/delegate families | A literal 1 constrained to zero prevents every visit, including helpers and alternative stages |

Original inputs, old output wire positions, ports and calls are unchanged.
Added guards do not extend a pure helper's logical return prefix. Guards refer
to actual source port expressions, before the existing compiler packs control
fields; they do not assume physical witness positions survive lowering.

The raw control width is 11; prepared CALL 28 has 33 words with its original
target at positions 17–19; root packet 91 has 28 words with kind at 6, stage at
1 and original target at 10–12. The generator asserts these widths whenever a
selected first tag can enter the corresponding protocol. The source contracts
are [control construction](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L50-L56),
[CALL prepared prefix](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L29-L43)
and [root packet layout](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L23-L37).
Transport packing leaves the dispatch word unchanged: [control.rs:78–98](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/src/programs/evm/control.rs#L78-L98).
The new canonical-dispatch constraint makes high conformation bits impossible
in this key rather than relying on a host convention about them.

The first generation attempt stopped on an ambiguous raw 20-word port rather
than weakening the 11-word control contract. The exact source is ID 583,
`trie_leaf_decode_storage_buffer_0`, receives[0], first field outputWord13.
Its source selects summary tag 76 or 86. Both have bits 2 and 6 fixed to one,
so neither can equal control tag 2. The recognizer now proves such constants
by lazy affine cancellation through original Boolean gates and existing
zero-input constraints; unknown nonlinear AND values remain opaque symbols.
The constructor is [TrieLeaf.lean:16–42](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/ZoltraakEVM/ZkEvm/Circuit/TrieLeaf.lean#L16-L42),
with its [actual summary port](https://github.com/morgana-gpt/zoltraak/blob/c97d43383b08b9c1d3235ebe93dddd8430b87e90/ZoltraakEVM/ZkEvm/Circuit/TrieLeaf.lean#L58-L70).
The fixed-key domain excludes native root calls; child ECRECOVER remains the
installed owned path. This matches the current block's ordinary root targets.

This is a **fail-closed overlap key**, not full Shanghai completeness. If a
program encounters a byte defined only in the later profile, the restricted
key rejects the trace; it does not prove Shanghai's undefined-opcode fault for
that byte. Ordinary addresses 10–17/256, delegation, CREATE/SELFDESTRUCT and
unsupported native outcomes are excluded domains, not silently reinterpreted.
The original `opcodeDefined` behavior is usable only inside this restricted
no-later-opcode domain. Full fork-specific successor/fault completeness stays
open. A matching host trace or final root does not prove that domain.

The generated manifest records each original source index/name, before/after
record hashes, every asserted guard's original port expressions/output word,
exact added AND/XOR/constant gates and explicit pure return prefixes. These
gate/guard counts must **not** be treated as compiled Boolean rows. The actual
compiled costs are now measured in the checked gate below; source geometry is
not an active workload or full-block timing estimate.
`restricted_shanghai::audit_rust_tail` additionally requires a fixed differing
bit to exclude all affected protocol paths and lifecycle 22 from every
unchanged Rust-tail port. Ambiguous tags reject key construction.

## Checked source/local gate and remaining proof obligations

The checked worker export is SHA256
`c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff`.
New-gate reachability pruning removes only appended gates unreachable from
appended guard outputs. Original gates, wires, output positions, ports, calls
and logical return prefixes stay fixed. All 670 records without new guard
outputs are canonical-byte-identical. The pruned 855-record JSON is SHA256
`4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e`.
It retains 35,075 new gates: 370 constants, 13,294 XOR and 21,411 AND gates.
The earlier pre-pruning generation is retained separately as historical data.

The accepted core compiler, source
`40975fb1eab0be883f924073c25b926482462bd1`, measures:

| Source geometry | Original 897 | Guarded same 897 | Appended worker |
|---|---:|---:|---:|
| Boolean RCS rows | 931,121 | 952,834 | 733 |
| Witness words | 41,072 | 41,410 | 41 |
| Boolean affine variable terms | 4,907,995 | 4,998,344 | 3,041 |
| Boolean affine nonzero constants | 487,897 | 504,415 | 417 |
| Tuple words | 98,254 | 98,254 | 160 |

Guards add 21,713 Boolean rows (2.332%) and 338 witness words. The full new
898-source directory, including the worker, has 953,567 Boolean rows and
41,451 witness words. Coefficient counts above cover Boolean ABC matrices;
full transport matrix nonzeros and prover performance are not claimed.

All original raw gate/output/zero/port/call/return prefixes and 897 names/IDs
passed. Compiled constraints and ports require a checked coordinate mapping:
712 components are byte-exact, 144 use a verified identity candidate and 41
use a verified nonidentity map. Every original Boolean row, including constants
and full multiplicity, occurs under the map in the guarded relation. Every
original port bit expression matches. A strictly monotone injective word map
preserves bit offsets. For any satisfying guarded witness, reading its mapped
words therefore gives an original witness satisfying the old equations with
identical resource tuples; uniqueness of the certificate is unnecessary.
All 42 Rust-tail components remain byte-exact, their 94 ports pass the fixed
protocol audit, and the bridge's full receipt-tag/no-private-consumer audit
passes.

Identity and forced-map-plus-identity candidates are accepted only by the same
independent full certificate verifier. Bounded search is a fallback: at most
8 residual words, 256 values per domain, 1,000,000 domain-candidate rows and
50,000 attempted assignments. Exceeding a bound rejects. No recursive search
was needed in the accepted v7 run. No compiled-contradiction/vacuous mapping
case is installed. Two extra paired conditional-kernel controls per original
Lean body (1,710 total) reproduce all used-wire values, requests, returns and
resource tuples. Their synthetic arguments/replies can be outside the profile;
they supplement, rather than replace, full equation/port correspondence.

Two actual byte pairs from transactions 16 and 22 passed local equations and
exact owned-fragment boundary checks. Run 18,884,864, children 1,016/1,022 and
start clocks 100/200 are explicit conditional test context, not a claim of
actual block component metadata. Six gas/clock/padding controls reject. Two
changed-output receipts remain locally valid, demonstrating that local
transport is not recovery verification. The existing outer checker in public
NativeReceiptV1 mode accepted both valid receipts; the forged array rejects
on its first cryptographic mismatch before checking its second receipt. Both
actual signatures are low-s; a high-s positive control remains pending.

The complete 3.96 MB coordinate certificate and raw compiled-cost report remain
outside Git, hash-pinned by compact evidence in
`benchmarks/real-transactions/ecrecover-checked-v1`. No complete message claim
can import the fragment's private initial control/RAM endpoints. Next is an
actual complete owned CALL/native/frame-return IOP proof with typed public
receipt binding and invocation completeness, followed by the remaining fork/
gas audit. The source/local/outer gate alone is not that proof.

Only the ECRECOVER 3,000-gas debit is implemented by this new worker. The used
opcode/gas audit remains explicit: EIP-150 cap/stipend, warm/cold CALL and
account access, immediate memory expansion/copy, SSTORE current/original and
EIP-3529 refund behavior, EXP/dynamic arithmetic and all scalar bounds.
Shanghai sender/coinbase/native/access-list warmth, intrinsic gas, nonce,
prepayment, capped refund, proposer tip/base-fee accounting and exclusion of
EIP-7623/7702 admission rules belong to the real outer verifier. No statement
of general Shanghai refinement, formal proof or finished full-block validation
is made by this checkpoint.

## Integrate the checked profile into the actual witness generator

This transition needs a driver-only rebuild against the existing frozen core
`40975fb1eab0be883f924073c25b926482462bd1`; its compiler, native coordinator and
typed public bridge already expose the required APIs. It remains an unexecuted
integration step, separate from the checked source/local gate above.

1. Pin the guarded 855-record JSON SHA256
   `4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e`
   and the separate worker export SHA256
   `c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff`.
   Call `compile_with_appended_workers`, preserving names/IDs 0–896 and
   requiring the exact worker name at 897. Do not concatenate the worker into
   the Lean JSON: that would shift the Rust tail. Run `audit_rust_tail` and
   construct `MessageProofBridge` for this fixed source before admitting its
   key. [Compiler and append order](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/src/programs/evm/circuit.rs#L419-L539).
2. Replace the actual generator's original-source hash/897-only setup, and use
   the guarded raw descriptors for candidate gathering and the raw pure-callee
   directory. Certify pure roots against this same compiled 898-entry Program.
   Regenerate every prelude, provider and body frame. The raw argument/call/port
   ABIs are preserved; old physical frames are not reusable because the guards
   change witness widths and some compiled column coordinates.
   [Current fixed inventory setup](https://github.com/morgana-gpt/zoltraak/blob/02fde288bd3c0ee371091d67b09fcd8e8cb51652/benchmarks/real-transactions/tx0_entry_prefix.rs#L2143-L2189).
3. Schedule native work only from the actual emitted tag-30 frontier. CALL's
   mixed tag-2/tag-30 sender is compiled to nine words, whereas the worker's
   literal native receive has eleven with three zero suffix fields. Check the
   fixed schema's eight meaningful words and required-zero suffix under the
   bus's zero extension; raw vector-length equality is insufficient. Never
   decode a native request as `ExecutionControl`.
   [Exact packing rule](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/src/programs/evm/circuit.rs#L73-L111).
4. Obtain the descriptor and four parent input words with their current clocks
   from the generated ledger. Materialize child output RAM0/index0 only through
   the actual entry-emitted scratch demand. Execute the bounded worker through
   `ecrecover::execute`, retain its ordinary kernel recipe, and join its real
   halt-16 with the retained child lease-25 through frame return and copy/resume.
   Host output bytes may be advice but never recovery authority.
   [Coordinator and exact fragment rows](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/src/programs/evm/ecrecover.rs#L48-L84).
5. Collect the generated receipt rows into `MessageClaim.native_receipts` and
   require complete local/resource closure plus the independent recovery check
   on those same public rows. Existing `Operation::Kernel` can record the worker;
   no message-plan operation variant is needed. The bridge's source-tag audit
   forbids private receipt consumers. Its fixed source count is now 898, entry
   index 898, and public schemas 13, for 912 total bridge components. Construct a
   new key; neither the original key nor its saved proof is reusable.
   [Receipt audit](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/src/programs/evm/message_proof.rs#L128-L168),
   [bridge construction](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/src/programs/evm/message_proof.rs#L240-L289).

The fixed overlap exclusions and bounded success domain above remain mandatory.
The actual complete CALL/native/return/public-receipt proof, invocation
completeness, and full block composition have not followed from the local gate.
