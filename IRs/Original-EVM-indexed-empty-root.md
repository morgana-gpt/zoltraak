# Dynamic-allocator route for the actual empty tx29 message

Source-only, uncompiled and unrun. This leaf changes only the existing
`tx29_message_plan.rs` and adds `message_empty_root.rs`. No opcode driver, core,
runtime, circuit, fork selector, claim schema or fixture is changed.

The audited block has exactly one zero-opcode root trace: transaction 29, an
existing empty-code recipient and a value transfer between distinct existing
empty-code accounts. Its caller is also the block beneficiary; its real
post-prepayment P29 balance is required. The parent-state caller balance is
not a substitute. This adapter remains restricted to that exact signed-transaction
identity/admission and independent P29/Q29 result profile, not arbitrary empty
or failed roots.

## Frozen helper API

```text
message_empty_root::execute(
  program, names, boundaries, checked_data, transaction_index,
  actual_incoming27
) -> EmptyRoot {
  plan, witness, validation, initial_allocator, final_allocator, metadata
}
```

`witness` is the actual typed MessageWitness with frames and claim.
`validation` is the result of actual complete MessagePlan validation.
`transaction_index` must be 29. `actual_incoming27` must be the real incoming
`[27, next_owner]`, nonzero and below 2^32, passed from the preceding message's
actual endpoint for an aggregate. It is not reset to 1.

The caller pins the actual guarded source and worker before supplying the
compiled program. The helper requires 898 uniquely named physical components,
with the existing ECRECOVER worker at appended index 897, but never visits it.
Shape/name checks do not independently authenticate a fork profile; the fixed
source/key remains the caller's responsibility. All original component calls
are resolved against the supplied source directory. No source ID or frame is
remapped or imported from the standalone proof.

The selected schema-2 provider input is checked against the exact indexed phase
directory, transaction hash and all four root labels. Before/after account
values come from `accounts[address].before` at P29 and `.after` at Q29, with
primary hex fields parsed explicitly. No S0 facts or caller balance constants
are consulted. Raw node RLP/digest pairs become actual trie-job candidates;
source hash/trie work binds them under the selected public roots. No metadata
flag supplies MPT authority. Missing account/field/node data fails closed.

## Existing actual recipe, parameterized rather than relabelled

The old checked standalone recipe is reused through its new `indexed_plan`
function. Its original CLI still calls the same build with incoming `[27,1]`;
no historical proof/input file is rewritten. The legacy node/account/domain
checks, public expected values and kernel/coordinator order are retained.
[Existing source recipe](https://github.com/morgana-gpt/zoltraak/blob/327cb7daabe406ab0c9c6290f7b57a83cafe4f1d/benchmarks/real-transactions/tx29_message_plan.rs#L238-L317).

The only owner-dependent construction changes are:

1. Run the real `root_message_begin` using the supplied incoming allocator.
   Check its actual received27, derive root frame from emitted pending91 and
   verify the actual emitted27 advances once. Scratch ownership uses that
   emitted frame, not a literal frame 1.
2. Run the existing zero-job catalogue finish, root call resolution, funded
   distinct value transfer, root frame entry and `root_launch_empty`.
   No opcode or synthetic STOP is needed: the empty-launch component emits
   the actual halt16, which the actual halt/settlement components consume.
3. Run the existing RootPublic, account-trie, RootStateSelected, RootAuxiliary,
   scratch declarations and journal declarations. The trie job takes the
   current unique positive27 discovered from generated source messages,
   rather than assuming frame+1 in the adapter.
4. Require exactly the supplied negative incoming27 and the actual positive
   outgoing27 in the generated recipe balance. Compare the final endpoint to
   the real trie job's allocator report. The actual claim records these two
   endpoints; no guessed final offset is used.

The zero catalogue count and empty handle/size are the existing reviewed
empty-code domain, bound by authenticated empty code hashes and the actual
source resolution/entry sequence. There is no code-image preload or guessed
nonempty code handle. Journal keys 0 and 1 and run-scoped declaration namespaces
remain semantic local keys; they are not global allocator IDs and are not
shifted with the incoming frontier.

The helper replays the resulting complete MessagePlan through frozen existing
APIs and requires its actual claim equal both `plan.claim` and the independent
indexed claim assembled with the actual boundary endpoints. No private halt,
lease, memory, journal or trie endpoint is admitted at the public boundary.
Actual complete validation remains the authority for local equations and bus
closure, not the helper's bookkeeping or metadata.
[Existing complete replay/validation](https://github.com/morgana-gpt/zoltraak/blob/327cb7daabe406ab0c9c6290f7b57a83cafe4f1d/src/programs/evm/message_plan.rs#L69-L128).

## Main-driver seam and remaining gate

Protocol owns the indexed main. It can dispatch to this helper only when the
selected actual trace is empty, before calling the nonempty-code prelude.
It passes the same selected boundaries/provider input, guarded program/names
and actual initial allocator, then exports the returned plan/witness/validation
through its existing artifact path. No Hot control, child frame map, child25
lease, opcode row or resume is invented to make an empty trace nonempty.

The zero-opcode/native/CREATE/SELFDESTRUCT exclusions are also checked against
actual regenerated frames. Public events/native obligations are empty in the
independent tx29 result. Generation/proof under the guarded source and a
nontrivial incoming allocator are still pending. The legacy owner-1 behavior is
intended to retain the same recipe, but no regression run or byte-identity
result is claimed by this source leaf. Root controls the later serialized gate.
Signed transaction admission, prepayment/fees, source semantic compatibility,
receipts/withdrawals and full-block proof remain separate obligations.
