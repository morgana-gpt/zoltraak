# Owned ECRECOVER worker and restricted Shanghai overlap key

This began as a source-first implementation checkpoint. The fresh Lean worker
and focused export have since passed. The guarded-catalogue retry also passed
after the fixed-bit recognition correction described below. The latest pruned
netlist preserves all 855 original Lean interfaces and adds 303 guard words
across 185 sources; the other 670 records are canonical-byte-identical.
These are raw netlist counts: no worker proof or accepted full
compiled guarded-program row measurement has run yet. It imports the separately
published typed native/batch boundary at `8e58a09d745e0f9d90fac107f077f436398b2359`.
The cryptographic checker remains a mandatory deterministic outer-verifier
obligation; this worker does not implement secp256k1 in the IOP.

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
compiled G/B/M deltas and per-source matrix costs remain mandatory checks.
`restricted_shanghai::audit_rust_tail` additionally requires a fixed differing
bit to exclude all affected protocol paths and lifecycle 22 from every
unchanged Rust-tail port. Ambiguous tags reject key construction.

## Pending gate and remaining gas audit

Before accepting this profile: build/export the focused worker; generate the
guarded JSON and full guard manifest; compare all original interfaces/IDs;
compile the 898-source program; check the unchanged Rust tail, tag collision,
actual added rows/words/terms and all layout bounds. Then prove the real
128→32 receipts in owned CALL/return contexts and reject changed input/output,
gas/clocks/padding/missing receipt and every forbidden pooled selector. High-s
native success must remain a positive outer-check case. No full library rebuild
or new test framework is required by this source plan.

The checked source-generation hashes and complete per-source guard manifest
are retained in `benchmarks/real-transactions/ecrecover-source-v1`. The focused
worker export is SHA256
`c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff`;
the restricted 855-record JSON is SHA256
`81068567e4e5e14179780c35ad5cae8460134515754e06d2ce26ba846edff750`.
The generated netlist adds 553 constant, 80,094 XOR and 88,677 AND gates. No
pure return prefix required a change in this actual input catalogue. Existing
assertions, original gates and ports were retained; the new constraints narrow
the accepted domain. These generation checks do not yet establish that all
actual block witnesses satisfy the narrowed domain.

The next source checkpoint adds new-gate reachability pruning before the cost
gate. Only newly constructed gates unreachable from the appended guard outputs
are removed. Every original gate and wire is retained, kept new gates retain
topological order, and only new gate references and new output wire references
are remapped. Output bit positions and `zeroOutputs` do not move. A source
without appended guard outputs must canonical-hash exactly to its original
record. The historical pre-pruning export remains retained separately.

The pruned generation has since passed: it removes 134,249 newly constructed
dead gates and retains 35,075 (370 constants, 13,294 XOR and 21,411 AND gates).
All 670 records without new guard outputs are canonical-byte-identical to the
original. The resulting JSON is SHA256
`4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e`.
The first compiled comparison then stopped at ID 206 because a new guard
register shifts a physical transport expression by one word. No later native
fragment/outer check ran in that stopped gate.

The focused `ecrecover_source_gate.rs` driver compiles the original and guarded
catalogues with the checked worker appended, compares every original name and
compiled resource/call port, requires all 42 Rust-tail components to be exactly
equal, runs the fixed-tag/tail and typed bridge audits, and records actual
compiled row/term/word deltas. It then executes the two actual native byte
pairs inside explicit conditional fragment owner/clock contexts, persists
typed receipts and deliberately locally valid changed-output receipts, and
checks gas/clock/padding rejections. Those synthetic fragment contexts are not
asserted to be the actual block's component metadata. The separate outer secp
checker and complete CALL/return proof remain mandatory. This new driver is
source-only until its coordinated gate. The revised correspondence helper
independently checks original raw gates, outputs, ports, calls and logical
returns. It accepts only a strictly monotone injective old-word→new-word map
preserving within-word bit offsets. Port expressions seed forced bindings;
Boolean-row candidates propagate only bindings shared by every compatible
candidate. If propagation stalls, bounded deterministic certificate search
handles at most 8 residual words, with at most 256 values per candidate domain,
1,000,000 examined domain-construction rows and 50,000 attempted assignments.
Exceeding a limit rejects. The search stops at the first full certificate that
passes the independent acceptance check; uniqueness is not required. Every original row,
including constants and its full multiplicity, must then occur under the final map, and
every original port bit expression must match exactly. Non-Boolean original
components and all 42 Rust-tail components must remain byte-exact.

This is a conservative mapping class, not a general graph-isomorphism solver:
an equivalent compiler change outside that class is rejected. Original bits
not used by any equation or port impose no correspondence obligation. Two
additional paired conditional-kernel controls per original Lean body compare
actual generated used-wire values, requests, returns and resource tuples.
Their synthetic arguments/replies may violate the overlap guards; they are
functional correspondence evidence, not accepted EVM executions. They do not
replace the complete equation/port mapping check. The forced-only mapper
compiled but stopped at SHL component 49 with three unresolved words in gate
v5; no fragment or outer check followed. The bounded-search correction is
source-only and has not been compiled or run yet. Full certificates and search
work/limits are retained as hashed external artifacts; compact drift/cost
summaries can be published without duplicating those large coordinate files.

The bounded-search version compiled and resolved the prior three-word gap,
but v6 stopped at MCOPY component 225 with 9 residual words above its cap of
8. The next source-only correction first proposes identity and then the forced
map completed by identity. Each fast path is accepted only by the same
independent complete equation/port verifier. Its certificate kind is recorded;
recursive search limits remain unchanged and apply only when `used_search`
is true. No compiled-contradiction/vacuous mapping case is installed, and no
unmapped old rows are labeled verified. This candidate-first correction has
not yet been compiled or run.

Only the ECRECOVER 3,000-gas debit is implemented by this new worker. The used
opcode/gas audit remains explicit: EIP-150 cap/stipend, warm/cold CALL and
account access, immediate memory expansion/copy, SSTORE current/original and
EIP-3529 refund behavior, EXP/dynamic arithmetic and all scalar bounds.
Shanghai sender/coinbase/native/access-list warmth, intrinsic gas, nonce,
prepayment, capped refund, proposer tip/base-fee accounting and exclusion of
EIP-7623/7702 admission rules belong to the real outer verifier. No statement
of general Shanghai refinement, formal proof or finished full-block validation
is made by this checkpoint.
