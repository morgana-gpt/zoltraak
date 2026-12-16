# Root CREATE message entry

## Definition 1. Scope

This family continues the [clean admitted message](Concrete-root-admission.md#definition-1-scope-and-prelude)
for root CREATE. It derives the actual address, authenticates collision and
funding conditions, journals account birth/value effects, copies and scans
initcode once, then uses the [fresh root frame](Concrete-root-call-entry.md#definition-5-fresh-frame).
It implements transaction-style root CREATE, not a new system/static root
mode or root CREATE2. Nested CREATE/CREATE2 retain their separate components.

StateRootBefore is explicitly after transaction nonce/authorization/warm-set
preparation and before these message effects. The sender's transaction nonce
increment is already present. Initial gas is the admitted execution gas;
transaction intrinsic/initcode fees and upfront accounting belong to that
prelude. No CREATE-opcode price,63/64 split or second sender nonce increment
is charged here. Full transaction validation/fees remain outside this boundary.

## Definition 2. Work and stages

The exact91 packet and27-word physical payload are defined in
[entry work91](Concrete-root-call-entry.md#definition-2-entry-work91).
Root CREATE kind is literal1. Target begins as literal zero; code selection
fields are zero until the genuine initcode snapshot supplies handle/size.
Stages3/4/5/11/6/9/7 mean sender/address/collision/birth/initcode/copy-wait/frame.
There is no new flag or permission token. The family has nine components.

## Definition 3. Sender and address

`root_create_sender` takes37 scalars: payload27, current sender metadata4
at27…30, metadata timestamp31, balance4 at32…35 and balance timestamp36.
It authenticates current nonce>0 and derives oldNonce=currentNonce−1 with
no wrap. Positive value additionally authenticates balance≥value. Zero
value leaves its inactive balance pair unchanged. The metadata read advances
its timestamp; no sender state value is changed or journaled.

The component emits the actual address request

`[41,run,nextClock,0,caller3,oldNonce,0,0,0,0,0,0,0]`

and owned stage4 work at nextClock. `creation_address_create` constructs
canonical RLP([caller20,oldNonce64]) and uses the distinguished actual
Keccak finalizer. `root_create_address_join` has30 inputs (payload27 plus
reply target3), consumes matching42 and supplies the genuine target to
stage5. Top address bits are canonical at both42 and91 ports. There is no
assumption that the target differs from the sender or a native address.

## Definition 4. Target collision

`root_create_target` and `root_create_collision` each take38 scalars:
payload27, metadata4, raw code hash4 and metadata/hash/warm timestamps3.
Both authenticate actual target metadata, raw hash and prelude warmth14=1,
advance clock once, and leave those values unchanged. Collision means
nonce≠0 or (rawHash≠0 and rawHash≠Keccak(empty)).

Collision emits result71 directly, status2/gas0/empty output, without72 or92.
Its journal is still head0. A usable target continues to birth. The address
may equal the sender, but then the authenticated positive sender nonce makes
it collide; no cryptographic inequality assumption substitutes for this.
Initial absent and present-empty account encoding uses stored HEmpty/K0/S0;
the separate rawHash0 collision exception is retained faithfully.

## Definition 5. Birth and value transfer

`root_create_birth_zero` takes32 inputs: payload27, actual current metadata4
and timestamp. `root_create_birth_value` takes42: the same32, sender balance4,
recipient balance4 and their timestamps2. Both bind old nonce0 structurally
in the metadata receive and undo record, then set nonce1/existence1. They
preserve actual code handle/size/hash and storage of an existing target.
Only absent authenticated state has canonical empty code fields initially.
Created flag22/key0 changes0→1; no storage reset is inferred from created1.

These are the first message writes: consume literal journal head0, append
metadata at0 and created at1, and set head2. The positive component additionally
checks funding and distinct sender/target, debits/credits modulo2²⁵⁶, journals
both old balances at2/3 and sets head4. Nonce1 means even a positive recipient
wrap-to-zero is not an empty touch. No sticky-TouchBalance behavior is added.
Clock advances once; actual old values are coupled to the8/9/10 undo history.

The settled root protocol supplies initially created0 and unused journal cells.
These assumptions are owned root-prefix invariants, not arbitrary private
initializers. The separate prelude nonce/warm effects are never undone by
message failure. Existing target code can survive an empty runtime return:
entry does not assume that every collision-accepted account has EmptyHash.

## Definition 6. Initcode copy and scan

`root_create_initcode_empty` has27 inputs. It binds size0, allocates no
buffer, preserves the zero code selection and continues to frame initialization.
Constructor completion still consumes the real empty execution halt.

`root_create_initcode_start` has28 inputs: payload27 and actual global27
next-owner value. For positive size≤49152 already admitted by89, it allocates
one fresh handle K, emits nextOwner=K+1 and the following actual obligations:

* copy17: namespace2/immutable input owner+full64 offset → namespace0/K/offset0,
  count=validBytes=initcode size, forward, copy starts at clock+1;
*39: `[39,run,clock,K,size,clock,3]` for the existing after-copy join;
* scratch5: fresh RAM0/K with ceil(size/32) extent and final-clock promise;
* owned91/stage9 binding K and size while the caller waits.

The existing copy components preserve input values and update actual source
and destination timestamps. `code_load_after_copy` consumes genuine copy6
and39, then mode3 snapshot scanners declare immutable raw code5, JUMPDEST
bitmap1 and delegation properties7/key0. Mode3 emits44, not40/32/34/38.
There is exactly one input copy and no claimed initcode digest or Keccak call.

`root_create_initcode_join` has28 inputs: pending payload27 and actual scan
completion clock. It consumes matching `[44,run,ticket,endClock,K,size]`,
requires endClock>ticket and supplies stage7 work. Allocation/source range
and declaration obligations are not replaced by a host-side copy assertion.
Scanner promised raw/bitmap/property final timestamps must include later
execution reads; a runner may compute them and replay the declaration visit.

## Definition 7. Constructor result authority

[Frame initialization](Concrete-root-call-entry.md#definition-5-fresh-frame)
sets target ADDRESS/context, caller/value, depth0/staticfalse, refund0 and
empty calldata. Initcode is code, not calldata. It emits only
`[92,run,generation,frame,target3]`; CREATE never mints72.

The real constructor executes its scanned initcode with full admitted gas.
Its actual halt16 and92 are consumed by [root constructor completion](https://github.com/morgana-gpt/zoltraak/blob/23fd7a472357a28e32d02ef8646a93f0fa2f621d/IRs/Concrete-root-creation-return.md#L9-L31), which
performs code-size/0xef/deposit checks, the genuine runtime snapshot/hash,
actual code manifest creation and journaled installation before emitting71.
Empty runtime skips SetCode and preserves current code fields. Successful
root output remains the constructor runtime view. Failure result71 is
settled by actual undo to0, restoring message birth/value/code writes but
preserving the prelude nonce and imported warm set.

Receiving and resending unchanged16 to mint72 is forbidden: that16 pair
would cancel and permit unchecked success to use the ordinary adapter.
Direct71 completion preserves the actual deployment authorization boundary.
There is no fake parent frame or child token25.

## Definition 8. Composition boundary

The intended refinement is stated, not proved: given authenticated message,
prelude state/resources, actual code catalogue and unique allocator ownership,
these visits implement the message-entry portion of CREATE, followed by the
existing constructor and settlement protocols. Public StateRootBefore/After,
input/environment/history, output/log commitment and full transaction fees
remain separate linked obligations. This family alone is not root acceptance.

Initial catalogue40 joins finish strictly before root executionclock and
bind expected handle/size/hash. Constructor runtime tickets are actual halt
clocks; arbitrary globally unique job identifiers are not assumed. This
barrier prevents initial catalogue40 from substituting for runtime completion.

## Definition 9. Measured concrete cost

These are actual compiled sparse matrices, before any baseline Boolean
proof connection. Pure/native callees and repeated execution visits are
separate from this catalogue cost. All entry packets fit28 words; the
existing library native receipt maximum remains52.

| Component | Witness words | Boolean rows | Boolean terms | Send/receive |
| --- | ---: | ---: | ---: | ---: |
| `root_create_sender` | 47 | 960 | 5104 | 4/3 |
| `root_create_address_join` | 25 | 0 | 0 | 1/2 |
| `root_create_target` | 49 | 830 | 3701 | 4/4 |
| `root_create_collision` | 49 | 830 | 3700 | 4/4 |
| `root_create_birth_zero` | 27 | 129 | 639 | 10/10 |
| `root_create_birth_value` | 58 | 1187 | 6679 | 18/18 |
| `root_create_initcode_empty` | 24 | 0 | 0 | 1/1 |
| `root_create_initcode_start` | 31 | 315 | 1183 | 5/2 |
| `root_create_initcode_join` | 27 | 65 | 449 | 1/2 |

This family contributes 4,316 rows and 21,455 terms.

The full nineteen-message actual execution and malformed-boundary evidence
is described in [executable evidence](Concrete-root-call-entry.md#definition-9-executable-evidence-and-scope).
Three nonempty CREATE chains prove the concrete copy/scan/hash/installation
interfaces by actual matrix/receipt execution; source offset2⁶⁴−9 is never
narrowed to the child-RAM26-bit range.
