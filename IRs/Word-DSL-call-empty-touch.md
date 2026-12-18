# Existing-empty-account CALL touch

This source-only candidate closes one remaining CALL domain: zero explicit value sent to an ordinary, existing account whose authenticated nonce, balance and code length are all zero. It covers CALL (0xF1) and STATICCALL (0xFA). Every selected native address is excluded using the complete 160-bit address, so the special sticky RIPEMD touch is outside this leaf. CALLCODE, DELEGATECALL, nonzero transfer and deployment are separate domains.

The five bodies pass Lean export, fixed-registry image construction and five connected complete proofs. They add no channel, packet word or backend primitive. Existing checked source files are unchanged; aggregate catalogue adoption is a separate integration check.

## Resolved touch candidate

The two lookup bodies first consume the actual Prepared CALL packet. They authenticate the original recipient's block-scoped account metadata with literal nonce zero, code size zero and existence one, plus a separate actual balance history with literal payload zero. Code owner and persistent epoch remain the original recipient's actual full words. No zero-balance witness or independent trusted touch flag is introduced.

CALL/STATICCALL membership and ordinary-address membership are checked before emitting a Resolved packet whose existing `emptyTouch` coordinate is literal one. Every existing no-touch consumer requires that coordinate to be literal zero. This prevents a touch candidate from nondeterministically selecting the old no-touch completion.

Warm and cold lookup charge the actual 100 or 2600 access cost immediately, clear the parent's real return descriptor/size, and update transaction-scoped warmth. Cold lookup appends one ordinary warmth undo entry through the existing coupled journal protocol. Neither lookup changes the lifecycle marker; the actual entry-depth decision still comes first.

## Successful touch completion

Both successful bodies authenticate the actual parent depth below 1024 and the real reserved zero stack result. They consume the original recipient's transaction-scoped lifecycle kind 22, key 2, plus the actual owned journal head. A prior marker of zero appends exactly one undo entry with kind 22, the original recipient owner, the parent transaction scope, key 2 and literal previous value zero. Header, key and previous-value cells share one actual prior timestamp and one write timestamp. The head advances once. A prior marker of one performs no duplicate append and preserves the top; it still advances the actual head frontier and marker timestamp.

Both bodies write the reserved stack result zero → one and resume the actual cached parent dispatch, PC and packed hot context. Remaining gas is the actual post-lookup gas; no unused forwarded-gas advice is materialized for this empty execution. A cached shared fault clears gas only after the real touch and stack effects. No per-fault-byte component is introduced.

## Depth-limit failure

The fifth body authenticates a depth history containing literal 1024. It returns the already reserved result zero, preserves post-lookup gas and resumes the cached parent. It has no lifecycle or journal-head interaction. Account warming and its possible undo entry from the earlier lookup remain in the parent scope.

## Checked connected boundary

The gate starts from actual preparation/control/stack/code histories and uses typed account, warmth, lifecycle and coupled journal providers. Repeated success first produces marker one through a genuine earlier touch in the same parent trace, using the existing PUSH0/PUSH20 sources to rebuild the next CALL's arguments. The lifecycle provider's initial marker is always zero.

A cached-fault case uses the existing conditional RootLease → root failure join → real kind-22 rollback, without an injected private rollback cursor. That outcome owns the journal top in RootMessageOutcome rather than returning a final head token; until accounting/settlement supplies that successor, its initial owned head and coupled journal endpoints remain explicit conditional boundaries. Ordinary/static/repeated-touch cases can close through the existing head provider. Transaction admission, expected account/code-root authentication, the RootLease issuer and settlement/deletion remain external obligations.

## Concrete layouts and proof results

| Source conformation | Primary words | Arithmetic image words |
| --- | ---: | ---: |
| Warm original-recipient lookup | 52 | 85 |
| Cold original-recipient lookup | 58 | 100 |
| First lifecycle mark | 45 | 78 |
| Already-marked lifecycle | 42 | 68 |
| Depth-limit failure | 30 | 28 |

Complete proof sizes are 90,336 bytes for warm first touch, 89,248 for a successful static-context STATICCALL, 90,440 for depth failure, 93,952 for the actual repeated CALL trace and 115,624 for cold cached-fault/rollback. The repeated program uses one code word containing CALL, five PUSH0 operations, PUSH20 of the real target, another PUSH0, CALL and STOP. Both CALLs authenticate their actual arguments, timestamps and code fetches; their one lifecycle undo entry is shared until enclosing rollback.

Eight fresh false proofs reject no-touch consumer substitution, already-marked substitution before a real first mark, coherent nonempty nonce/balance facts, a forged saved undo key, duplicate marking in the repeated trace, a forged rollback saved value and missing RootLease authority. Another 110 native guards reject excluded opcode/native-address assignments. These are executable protocol gates, not Lean equivalence theorems or performance measurements. The actual generators, Rust driver, source pins, hashes and replay wrapper are published in `benchmarks/word-chiplets/call-touch-replay/`.
