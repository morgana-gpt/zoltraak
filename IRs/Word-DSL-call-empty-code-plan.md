# Empty-code CALL boundary review

This source-level review preceded the implemented
[no-touch empty-code family](Word-DSL-calls.md#implemented-empty-code-completion-without-lifecycle-touch).
Its touched/native/lifecycle extensions remain a plan. The document separates
the reference limitation from the actual direct completion and from missing
producers; it makes no formal equivalence claim.

## Definitions

An **empty-code completion** is a successful CALL-family entry decision with
resolved native flag zero and executed code size zero. It returns success to
the parent without executing an opcode body. The **original target** is the
address in the prepared CALL packet; it remains distinct from any code
delegation destination. A **touch candidate** is the original target whose
successful zero-value CALL or STATICCALL must mark it for empty-account
deletion. The marker is a transaction-lifetime history, not code metadata.

An **entry soft failure** instead returns zero because depth or balance
prevents entry. It must precede any value transfer or lifecycle touch. An
undefined cached parent successor is a completed-next-fault continuation:
the CALL's actual effects occur before the parent enters shared fault.

## What the existing reference specifies

The [deterministic entry decision](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/EVM/Frames.lean#L15-L40)
checks depth first. Depth 1024 fails; a zero explicit amount then needs no
sender-balance read. A nonzero CALL/CALLCODE amount requires the actual
parent storage owner's balance even for self-target CALL or CALLCODE.
DELEGATECALL has zero explicit transfer even when its inherited CALLVALUE
is nonzero.

The same function forwards gas before the decision. With available gas A,
forwarded gas F and stipend S, a soft failure returns A + S. A successful
empty-code execution also returns A + S because it uses none of F + S.
For the current zero-explicit-transfer domain S = 0, so a direct completion
can retain A without materializing forwarding or return-gas arithmetic.
It still checks actual depth below 1024. Nonzero-value overflow and transfer
conditions belong to a later domain.

The deterministic function always issues child entry, then fetches virtual
STOP for empty ordinary code. A direct no-child completion is an explicit
implementation choice that must preserve its parent-visible result, gas,
return data and state effects. No formal refinement proof is part of this
implementation pass.

There is an important reference limitation: its
[Journal and Undo constructors](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/EVM/State.lean#L118-L149)
contain created/destroyed markers but no empty-touch or sticky-touch state.
Its [account touch](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/EVM/Resources.lean#L69-L77)
only manages warmth; its
[transfer](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/EVM/State.lean#L238-L248)
does nothing for zero value or self-target. These functions alone therefore
cannot establish the repository's more complete empty-deletion policy.

## Lifecycle policy already present in the legacy circuits

The [legacy resolver](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L71-L79)
derives a touch candidate exactly when the operation is CALL or STATICCALL,
explicit value is zero, the original account exists, and its nonce, original
code size and balance are all zero. CALLCODE and DELEGATECALL do not qualify.
Code size alone does not establish this predicate. A successful metadata
lookup must authenticate the actual balance when nonce/code/existence make
that read necessary. Depth or balance soft failure applies no marker.

The [legacy touched entry](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L288-L306)
reads the actual canonical kind-22/key-2 marker, sets it to one, and appends
one real undo triple only on a zero-to-one transition. It also handles a
separate nonrollback sticky key-3 marker for original RIPEMD target 3.
Ordinary nonnative targets exclude address 3; that sticky path is outside
the proposed first fragment. Successful empty-code completion needs no child
rollback mark, but an enclosing ancestor must still be able to undo key 2.

The [legacy final-presence predicate](https://github.com/morgana-gpt/zoltraak/blob/03ec09c347a9e2f78b43538e90484c77aa6716e9/ZoltraakEVM/ZkEvm/Circuit/TrieAccountValue.lean#L69-L73)
deletes an existing account if destroyed, or if touched/sticky and finally
empty. A Word DSL touch producer is not by itself settlement: actual
postrollback marker/account histories must feed actual settlement and
account/code authentication before a later transaction; those producers are
still outside the current fragment.

## Implemented no-touch boundary

The [direct completion](https://github.com/morgana-gpt/zoltraak/blob/22296882c1dc2746079c9ca1fc36d4e4e88767ef/ZoltraakEVM/ZkEvm/WordDsl/CallEmptyCode.lean#L149-L199)
uses the following owned inputs:

1. The existing valid zero-explicit-value resolved packet, binding native,
   executed size and touch candidate to literal zero.
2. The actual parent depth history, constrained below 1024 with a strict
   earlier timestamp.
3. The actual reserved result history at the original CALL ticket and
   resulting stack index, with all four prior words literal zero.

The source writes result one, advances the actual depth timestamp and resumes
the cached parent PC/dispatch/hot. For ordinary cached dispatch it retains
available gas; for the existing shared-fault dispatch it clears only gas.
Return data remains empty from preparation/resolution. It allocates no child,
reads no first code word and emits no child, allocator, declaration, return
or copy-completion token. A no-touch completion needs no undo-head access.

The [two actual resolver producers](https://github.com/morgana-gpt/zoltraak/blob/22296882c1dc2746079c9ca1fc36d4e4e88767ef/ZoltraakEVM/ZkEvm/WordDsl/CallEmptyCode.lean#L33-L143)
authenticate metadata and full balance, then prove why touch is absent.
This includes CALLCODE/DELEGATECALL, absent original accounts, positive-nonce
accounts and positive-balance empty-code accounts. A literal zero candidate
accepted from an external resolved packet remains only a local boundary
assumption until those producers are connected. The four existing high/low
nonempty lookup source records remain exactly unchanged. The shared depth
body intentionally drops only its nonempty-code restriction; it is reused
for empty packets instead of adding another depth component.

Cover the remaining existing-empty CALL/STATICCALL case through an explicit
touch-producing resolver and a rare entry body. It must consume actual
key-2 history, current head and coupled zero journal triple, preserve the
transaction scope, prove frontier/timestamp/order bounds and bind the append
to the actual prior marker. No marker may be inferred from fixture values
or from code-size zero alone. Account/lifecycle providers initialize and
close these histories; they do not manufacture the transition.

## Required boundaries still outside this plan

Account/code admission must bind original metadata and the complete code
length to the actual object. Delegated and native target selection remain
separate resolution work. The account provider's existence flags and raw
endpoints do not prove root admission, settlement or deletion coverage.
Nonzero value needs actual sender/recipient balance histories, affordability,
checked stipend/returned gas and correctly journaled transfer/account creation.
The sticky RIPEMD exception belongs to its real native/touched producer.
The deterministic-reference lifecycle limitation should remain visible until
its semantics are reconciled; no broad equivalence claim is justified by
the current narrower successful traces.
