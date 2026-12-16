# Root execution results and native identity

This layer transports a retired root frame's output and implements root
identity directly over immutable input. It sits below transaction admission
and above public-output binding/finalization. Three concrete matrices provide
one root halt adapter and two identity conformations. Existing
[child identity](Concrete-identity.md) and ordinary halt protocols are unchanged.

## Definition 1. Root authorization and result

A **root-frame token** is `(72, run, rootFrame)`. [Root CALL frame initialization](Concrete-root-call-entry.md#definition-5-fresh-frame)
supplies it once for an ordinary bytecode/native root frame. Constructors
use their separate [context 92](Concrete-root-creation-return.md#definition-1-constructor-authorization-and-raw-halt)
and emit 71 after deployment checks, without 72. Frame allocation and ownership
must prevent assigning that token to an unrelated child or emitting a second
token for the same execution. It authorizes one terminal root result.

A **root execution result** is the ten-word tuple

`[71, run, frame, clock, status, gas, outputNamespace, outputOwner, outputOffset, outputSize]`.

Status 0 succeeds, status 1 reverts and status 2 faults, according to the
existing [halt interface](Concrete-frames.md#definition-2-halt-record).
The four output fields describe a byte slice. Namespace 0 means frame RAM;
namespace 2 means immutable root input. This result records execution's
answer. [Root settlement](Concrete-root-settlement.md) supplies failure rollback
and success refund transport. Final state authentication and the binding of
output bytes to the public statement remain separate stages.

## Definition 2. Root halt adapter

`root_halt_adapter` consumes the [root-frame token](#definition-1-root-authorization-and-result)
and an ordinary halt

`[16, run, frame, clock, status, gas, outputOwner, outputOffset, outputSize]`.

Run and frame are shared variables in both receive ports. It emits the
[root execution result](#definition-1-root-authorization-and-result) with
namespace 0 and every halt field preserved. It does not advance the clock,
read RAM, charge gas, or add local equations. Validity of status, returned
gas and RAM geometry comes from the owned halt producer. No new restrictive
range is imposed on an already valid root halt.

A child halt with a different frame cannot match the root token. Two adapter
visits require two tokens, even if supplied identical halt tuples. Root
authorization and exact linear matching provide this separation; no extra
root/child permission flag is checked in a hot context.

## Definition 3. Root identity input and price

Root identity consumes the same native-control shape as child precompiles,
with literal address 4:

`[30, run, rootFrame, clock, 4, 0, 0, gas, 0, 0, 0]`.

It additionally consumes the [root-frame token](#definition-1-root-authorization-and-result)
and authenticates cold-frame field 0x100 as
`(inputOwner, inputOffset, inputLength, 2)` at its previous timestamp.
The namespace 2 slice belongs to immutable input and is stable for the whole
execution. Input owner and byte offset retain their full 64-bit carriers.

For length L, the exact EVM identity price is 15 + 3·ceil(L/32). The admitted
gas G is below 2³². If L≥2³⁶, the price is at least 6,442,450,959, already
above every admitted budget. Therefore all successful lengths fit 36 bits.
On that domain, adding 31 uses 37 bits, the rounded word count uses 32 bits
and the complete price uses 33 bits. No full-width `L+31` is allowed to wrap.

The native gas receive port uses a zero-extended 32-bit expression. The
normal descriptor length port similarly uses a zero-extended 36-bit
expression. Their private local carriers may have ignored high bits, but an
incoming wire tuple outside those bounds cannot match. This binds canonical
logical inputs without spending rows on redundant private high-bit pins.

## Definition 4. Successful identity view

`root_identity` requires the exact 33-bit quote to fit the gas budget and
deducts it immediately. For nonempty L, a full 65-bit addition checks
inputOffset+L<2⁶⁴. This preserves large offsets and detects their carry; it
does not narrow the byte address to a child RAM range.

The result has status 0, gas G−price and clock+1. For L>0 its output is
`(2, inputOwner, inputOffset, L)`, the same immutable byte slice. For L=0 it
canonicalizes output namespace, owner, offset and size to zero. Empty input
therefore accepts an arbitrary 64-bit offset, including 2⁶⁴−1, without reading
or validating a nonempty range.

The cold descriptor is preserved exactly, including its original owner and
offset for an empty slice. Its timestamp advances to the incoming execution
clock. The result is exposed one clock later, after that update. Timestamp
monotonicity and clock-overflow checks reject stale/wrapping transitions.

There is no source-byte visit, copy, allocation, child output buffer or RAM
declaration in identity. Its returned view has the immutable input's lifetime.
In particular, neither the 21-bit paid-RAM extent nor the 26-bit child byte
range constrains this root output.

## Definition 5. Unaffordable identity

`root_identity_out_of_gas` authenticates the full 64-bit descriptor length.
It accepts exactly when either a bit above bit 35 is set, or the exact
33-bit price of the low 36-bit length exceeds G. The first condition proves
unaffordability independently of the low bits; in that case no wrapped or
truncated price is used as the full quote.

The component consumes the root token, preserves the complete cold descriptor,
advances its timestamp and emits status 2, gas 0 and canonical empty output
at clock+1. It performs no source-byte access, so source endpoint checks are
unnecessary on this failure path. Gas, timestamp and clock interfaces retain
the same canonical/overflow rules as successful identity.

For a fixed admitted G≥15 the largest successful length is
32·floor((G−15)/3). At G=2³²−1 this is 45,812,984,320 bytes. The next byte
requires one additional word charge and is rejected. For G<15 even empty
identity is unaffordable.

## Definition 6. Owned message alphabets and lifetimes

Root admission owns production of channel flag 72 in its selected `(run, rootFrame)`
domain. This layer owns its consumption and the corresponding channel flag 71
results. Composition reserves every payload those result producers may emit,
including output views and gas fields, rather than only installed component
IDs. A root identity result consumes authorization directly; it does not also
emit a halt for the adapter to consume. Existing native hash/BLAKE components
instead retain their halt 16 interface and use the adapter once. BLAKE's
private channel flag 70 and the hash/copy protocols are separate alphabets.

Root input declarations/admission must bind the authenticated namespace 2
descriptor to the actual immutable input and its available extent. A metadata
view alone does not supply those bytes. RAM outputs transported by the
adapter remain stable after frame retirement, under their existing declared
lifetimes. Public-output binding must resolve the result's namespace and
check exactly its selected byte slice. Root state rollback/finalization must
interpret status and authenticate the resulting world state independently.

## Definition 7. Factories, local layout and measured costs

`rootNativeWorkers` exports exactly three new physical IDs.
`rootHaltAdapter` takes the eight halt fields without channel flag 16.
Both `rootIdentity false` and `rootIdentity true` take eight scalar inputs:
(run, rootFrame, clock, gas, inputOwner, fullOffset, length, descriptorTimestamp).
Existing control helpers and child input layouts are not changed.

| Component | Boolean rows | Boolean terms | Witness words |
| --- | ---: | ---: | ---: |
| `root_halt_adapter` | 0 | 0 | 8 |
| `root_identity` | 556 | 2,924 | 17 |
| `root_identity_out_of_gas` | 355 | 2,022 | 14 |

Each operation uses one visit. Identity has one cold-field read/update;
the adapter has none. Neither calls another component. The largest own
tuple is the eleven-word native-control record; the existing larger library
bus bound remains unchanged. Identity cost is independent of L, while its
EVM gas price still scales with the logical output length.

## Refinement statements and focused execution

The statements to prove are: an owned valid root token/halt pair is
transported with identical fields and namespace 0; successful root identity
returns exactly its authenticated immutable input slice and remaining gas;
unaffordable root identity faults exactly under the full-length price rule.
Each transition preserves unrelated resources and obeys its clock and
one-visit bounds. Conversely every admitted input with valid input geometry
and clock capacity has the corresponding finite implementation. These
statements remain conditional on root admission, source/lifetime ownership
and closed message boundaries; no formal proof is added here.

Focused temporary executions check actual matrices and complete ports for
lengths above 2²⁶, the maximum affordable view and its next-byte failure,
2³⁶ and 2⁶⁴−1 OOG lengths, empty huge offsets, and nonempty endpoint overflow.
They reject stale descriptors, clock overflow and normal/OOG branch misuse.
Canonical-port checks reject high wire gas/length aliases while allowing
unused private carrier bits. Matching root tokens close; wrong run/frame and
reused authorization do not. An actual previously checked SHA halt and a
REVERT halt are transported without a new tick. These are finite witnesses
and rejection checks, with no source test or proof files added.
