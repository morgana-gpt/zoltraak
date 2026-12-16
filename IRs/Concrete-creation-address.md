# Contract creation address derivation

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This resource service computes a proposed contract address for CREATE or
CREATE2. Its two finite components construct the Ethereum hash preimage, invoke
the existing Keccak finalizer and emit the last twenty hash bytes. It has no
account-state access, temporary memory, dispatch loop or Boolean Keccak
permutation. The distinguished Keccak-f component supplies the permutation.

## Definition 1. Address and word encoding

An address is an integer a with 0 ≤ a < 2¹⁶⁰. Its three scalar limbs are
(a₀, a₁, a₂), with a = a₀ + 2⁶⁴a₁ + 2¹²⁸a₂ and a₂ < 2³². An address in a
hash preimage is exactly twenty bytes in big-endian order, including leading
zeros. A 256-bit parameter or digest uses four scalar limbs, low limb first,
and exactly thirty-two big-endian bytes when included in a preimage.

The creator's local third limb is normalized to its low thirty-two bits at
the request receive port. Consequently an external request with any upper
bit set cannot match that port. Unused upper bits in the private local
carrier are ignored. The returned address's third limb is zero extended
from thirty-two bits and is therefore canonical.

## Definition 2. Request and reply

The fifteen-word channel flag 41 request is
(41, run, ticket, kind, creator₀, creator₁, creator₂,
parameter₀, parameter₁, parameter₂, parameter₃,
init digest₀, init digest₁, init digest₂, init digest₃).

For kind 0, the parameter is a 64-bit account nonce: parameter₀ is nonce and
the other seven parameter/digest fields are literal zero. For kind 1, the
parameter is a full-width CREATE2 salt and the init digest is Keccak of the
initcode. Each component receives its own literal kind, so other kinds have no
implementation. The zero fields of kind 0 are enforced by exact resource
matching, rather than accepted as unconstrained request fields.

The six-word channel flag 42 reply is
(42, run, ticket, target₀, target₁, target₂), using the canonical
[address encoding](#definition-1-address-and-word-encoding).

Run and ticket identify one outstanding request. The caller must avoid
ambiguous requests with the same pair and retain the association with its
suspended computation. The service owns channel flag 41 request consumption and
channel flag 42 reply production for the reserved run/ticket domain. Linkers must
reserve every possible channel payload and pure-call component ID involved
in the implementation; another component must not forge completions or
accelerator receipts. These are composition obligations, without a new
runtime permission primitive.

## Definition 3. CREATE preimage

For the [request](#definition-2-request-and-reply) with kind 0, the target is
the last twenty bytes of Keccak(RLP([creator, nonce])). The creator is the
fixed twenty-byte string from [Definition 1](#definition-1-address-and-word-encoding).
The nonce is an integer encoded canonically:

| Nonce n | Its RLP bytes | Preimage size |
|---|---|---:|
| 0 | 0x80 | 23 bytes |
| 1 ≤ n < 128 | The single byte n | 23 bytes |
| n ≥ 128 | (0x80 + b), then the shortest b-byte big-endian n | 23 + b bytes |

Here 1 ≤ b ≤ 8 and 2⁸⁽ᵇ⁻¹⁾ ≤ n < 2⁸ᵇ in the last case. The list's payload
has 22 bytes for the first two cases and 22+b bytes for the last case. Its
prefix is therefore 0xd6 or 0xd6+b. Byte 1 is always 0x94, bytes 2–21 are
the creator, and byte 22 is the nonce's tag or raw byte. Large-nonce payload
bytes begin at byte 23. These are the integer and short-list rules of
[Ethereum RLP](https://ethereum.org/developers/docs/data-structures-and-encoding/rlp/),
and the usual CREATE formula identified in [EIP-1014](https://eips.ethereum.org/EIPS/eip-1014#rationale).

`helper_CREATE_0xF0_address` computes the encoding in one component. For
nonzero n, floor(clz₆₄(n)/8) is the count of leading zero bytes. Subtracting
it from eight gives b. A separate test n ≥ 128 determines whether the nonce
has a tagged payload. The nonce is aligned by a left shift of 0, 8, …, 56
bits in its 64-bit carrier, never in a 256-bit carrier. For n = 0 the
three-bit leading-byte count truncates eight to zero; its unused payload
does not affect the selected one-byte encoding. Only bytes before the
computed length enter the finalizer's padding. The circuit computes the
byte count from n; it accepts no independent length or RLP witness.

## Definition 4. CREATE2 preimage

For the [request](#definition-2-request-and-reply) with kind 1, the target is
the last twenty bytes of
Keccak(0xff ∥ creator 20 ∥ salt 32 ∥ init digest 32).
This is the fixed 85-byte formula from
[EIP-1014](https://eips.ethereum.org/EIPS/eip-1014#specification).

`helper_CREATE2_0xF5_address` wires those bytes directly into native rate lanes.
It preserves all 256 bits of the salt and initcode digest. The service does
not hash initcode itself: the caller must obtain that digest from the
[byte-slice engine](Concrete-keccak-slices.md#definition-2-hash-request-and-completion)
or another authenticated hash implementation, and bind it to this request.

## Definition 5. Keccak call and result extraction

Each component constructs seventeen little-endian rate lanes by fixed byte
wiring, supplies twenty-five zero initial sponge lanes and calls the actual
43-input, four-result `keccak_final` component with the preimage length.
Both preimages fit below the 136-byte rate. That callee masks bytes past
the specified length, inserts Keccak's 0x01 suffix and final 0x80 byte, and
invokes the distinguished 25-to-25 Keccak-f component once. There is no
separate full-block absorption visit.

The four native result lanes contain consecutive groups of eight digest
bytes in little-endian order. For native lanes (h₀,h₁,h₂,h₃), the returned
address limbs are
(byteSwap(h₃), byteSwap(h₂), low 32(byteSwap(h₁))).
This selects digest bytes 12–31. Expected native results are private local
witness inputs, absent from the public request. Their call receipt must
match an actual finalizer visit, whose own permutation receipt must match a
valid native visit. Merely supplying an arbitrary expected digest cannot
satisfy the complete permutation boundary.

## Definition 6. Physical layout and measured costs

`creationAddressWorkers` exports two added physical component IDs.
`creationAddressWorker false` is CREATE; `creationAddressWorker true` is
CREATE2. They reuse existing finalizer and native permutation IDs.

| Local input positions | CREATE | CREATE2 |
|---|---|---|
| 0–1 | Run, ticket | Run, ticket |
| 2–4 | Creator limbs | Creator limbs |
| 5 | Nonce 64 | Salt limb 0 |
| 6–8 | Native digest lanes 0–2 | Salt limbs 1–3 |
| 9 | Native digest lane 3 | Init digest limb 0 |
| 10–12 | — | Init digest limbs 1–3 |
| 13–16 | — | Native digest lanes 0–3 |

The expression outputs are seventeen data lanes at 0–16, preimage length
at 17, target address at 18–20 and canonical creator top limb at 21. These
are call/resource port expressions; the components have no ordinary pure
function return. CREATE takes ten physical scalar inputs, CREATE2 seventeen.

| Component | Boolean rows | Boolean terms | Witness words | Largest own tuple |
|---|---:|---:|---:|---:|
| CREATE address | 577 | 2,692 | 20 | 49 |
| CREATE2 address | 0 | 0 | 17 | 49 |
| Shared finalizer, per invocation | 1,666 | 13,602 | 91 | 52 |
| Distinguished Keccak-f, per invocation | Native relation | Native relation | 50 | 52 |

CREATE2's construction, endian conversion and address extraction are wire
expressions; its zero Boolean-row count excludes both callees. Including
padding, CREATE uses 2,243 Boolean rows and CREATE2 1,666, plus one native
permutation visit each. Each request needs three total component visits:
the address component, finalizer and native permutation. Their combined witness
words are 161 and 158 respectively. The maximum receipt stays fifty-two
words, preserving the existing rounded sixty-four-word bus axis. There are
no memory visits. Caller suspension, initcode hashing and account updates
are separate costs.

## Refinement statement and client obligations

The statement to prove is: for an owned canonical
[request](#definition-2-request-and-reply), valid finalizer/native relations
and a closed call/resource boundary, any accepted complete implementation
trace emits exactly its corresponding CREATE or CREATE2 target, preserves
unrelated resources and has the three-visit bound above. Conversely each
such request admits that trace. This is a pending refinement statement;
the components are executable finite implementations, without a new proof
connection in this change. Computing the address needs no collision
assumption. Arguments about identity/authentication of hashed data remain
separate.

The EVM client must authenticate the creator and its pre-increment nonce,
apply nonce updates and rollback rules, charge gas, check static/depth/funds
conditions and destination collision rules, and run/publish initcode and
runtime code. In particular, [EIP-2681](https://eips.ethereum.org/EIPS/eip-2681#specification)
requires CREATE and CREATE2 to fail when the creator nonce is 2⁶⁴−1. This
address kernel still computes the mathematical CREATE formula for every
64-bit nonce, including that endpoint; it does not authorize account creation.

The Lean module builds. Temporary executable checks cover 77 CREATE
requests and 64 CREATE2 requests: nonce 0, 1, 127, 128, 255, 256, every
larger byte-count boundary and 2⁶⁴−1; zero, top-bit and patterned creators;
full-width salt patterns and several initcode hashes. They compare an
independent canonical RLP construction and byte-oriented Keccak, including
EIP-1014's published zero-salt example. Every execution checks actual finite
matrices, the 43-to-4 finalizer receipt, the padded 25-to-25 permutation
receipt and the complete request/reply boundary. Another 577 malformed
hint, creator, unused-field and native-frame cases are rejected. These
finite checks supply implementation evidence, not the pending refinement
proof. No example/test theorem or source test file is added.
