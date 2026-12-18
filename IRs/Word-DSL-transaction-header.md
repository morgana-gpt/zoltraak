# Transaction header admission

This work adds transaction admission before the existing root-message boundary.
It is independent of choosing a one- or two-tiling proof backend. The source
language remains the canonical word DSL.

## Scope and present status

The first authored source is the pure `transaction_header_fee_gas` helper.
It checks nonce increment, original/block gas bounds, complete intrinsic and
calldata-floor arithmetic and normalized 256-bit fee arithmetic. Lean compilation,
export and its complete public-call proof gate pass. No new admission channel
or trusted validity flag is added.
Its inputs are decoded fields and complete byte/list counts. Authenticating
those inputs to the envelope remains required; a prover-selected count is not
accepted as evidence about transaction bytes.

Complete transaction-header validation requires the following producers:

1. Canonical legacy/typed-envelope decoding, exact field widths and supported
   type selection, with the signed payload bound to the actual input bytes.
2. Chain/replay rules, destination/creation rules, exact access/blob/authorization
   lists and signature scalar rules for that type. Unsupported types reject.
3. The actual byte/list counts and full stateless nonce, gas and fee checks.
4. Signing hash and signature recovery, followed by actual sender account
   nonce, code eligibility, affordability and irreversible prepayment.

The existing [root-preparation contract](Word-DSL-root-preparation-plan.md)
defines the stateful ordering. Header parsing/signatures can precede the
preparation gate; account reads must use that gate's actual state frontier.
The root lease still requires a real issuer after those preparation effects.

## First arithmetic contract

Let G be the original transaction gas limit, Z/N the zero/nonzero data-byte
counts, A/K the access-list address/storage-key counts and H the authorization
count. Ordered duplicates are counted. Set tokens = Z + 4N and length = Z + N.
For creation flag C, the intrinsic cost is
I = 21,000 + 4·tokens + 2,400A + 1,900K + 25,000H + C·(32,000 + 2·ceil(length/32)).
The helper checks G ≥ I and G ≥ 21,000 + 10tokens independently, then returns
execution gas G − I. The floor is retained for settlement; it does not replace
I when deriving execution gas. Creation additionally requires length ≤ 49,152.
These rules follow [EIP-7623](https://eips.ethereum.org/EIPS/eip-7623),
[EIP-3860](https://eips.ethereum.org/EIPS/eip-3860),
[EIP-2930](https://eips.ethereum.org/EIPS/eip-2930) and the authorization charge
in [EIP-7702](https://eips.ethereum.org/EIPS/eip-7702).

The fixed profile is Osaka, matching the current message implementation.
Its [EIP-7825](https://eips.ethereum.org/EIPS/eip-7825) cap admits G = 2²⁴ and
rejects G > 2²⁴. This is a transaction-admission rule; the internal gas field
retains its existing width. Nonce 2⁶⁴−1 rejects because its successor cannot
be represented, as required by [EIP-2681](https://eips.ethereum.org/EIPS/eip-2681).
Historical block fixtures retain their original fork; they do not acquire
these admission/settlement rules merely by reusing their execution trace.

All five counts are checked as complete 24-bit values before arithmetic.
This rejects no valid transaction under the stated positive costs and cap.
Integer multiplication by the public prices uses bounded shifts and checked
integer additions. Field multiplication is used only for canonical selection.

For normalized maximum fee F, priority cap U and actual block base fee β,
require F ≥ β and U ≤ F, and return p = β + min(U,F − β), using all 256 bits.
Legacy fixed-price envelopes must normalize F = U = gas price in their real
type-specific decoder. The common arithmetic helper does not authenticate
that normalization. See [EIP-1559](https://eips.ethereum.org/EIPS/eip-1559).

The helper computes the nonce successor but performs no account update.
Affordability B ≥ G·F + value, blob affordability/charges, prepayment G·p,
authorization execution, refunds and final settlement remain actual integer
and stateful work. The products are not replaced by binary-field products.

## Validation and integration plan

One 68,960-byte complete proof covers sixteen genuine public calls against an
independent Python integer reference. Fourteen locally invalid header attempts
reject even when their public outputs match their actual generated frames;
four changed-output proof attempts also reject. Cases cover cap equality,
nonce exhaustion, a binding calldata floor, the exact initcode limit, fee ties,
near-2²⁵⁶ prices, duplicate-list charges and complete high-word/count failures.
The helper has 87 physical primary words and 324 arithmetic image words.
The [validation record](../benchmarks/word-chiplets/transaction-header-validation.json)
retains the actual commands, source/runtime hashes and complete reports.

The first real parsed-header case uses transaction zero from Ethereum mainnet
block 18,884,864 in RSP's pinned public RPC fixture. Its 59 data bytes contain
two zero bytes; its access list contains five addresses and twenty keys.
The complete public-call proof returns intrinsic gas 71,920, floor 23,300,
execution budget 126,817 and effective price 54,387,353,197 wei. Four altered
output proofs reject. The [real-input record](../benchmarks/word-chiplets/transaction-header-real-validation.json)
binds the raw signed-envelope hash, original block context and derived inputs.
This is arithmetic on those decoded fields and host-counted lists, not a proof
of decoding, signature recovery, account openings or Osaka block equivalence.
The source block retains its original Shanghai fork.

Source and driver publication required ordinary Lean identifier/array/export
syntax fixes before the accepted gate. The final check uses the corrected
source and the already accepted combined runtime; it adds no backend change.
A standalone arithmetic proof cannot authenticate an external count or sender.
Forged counts must additionally be rejected when their actual-byte/list
producer is connected; that integration is still missing.

The next integration step binds those inputs to the pinned public transaction
corpus and then to actual envelope/counting and signature producers. Until
those producers exist, this leaf is arithmetic coverage, not a validated
signed transaction or a gas/s benchmark.
