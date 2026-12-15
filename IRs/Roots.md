# Earlier batch authentication of an EVM message

See [One fixed-width program for an EVM message](Fixed.md) for the current lowering. This page describes the original batch algorithm and the shared trie encoding.

One admitted transaction executes a root message, possibly with nested calls. Its [transaction input](#transaction-input) contains a single initial state root. Its [claim](#claim) contains a single final state root. A prover chooses which accounts, storage slots and code images to open. Two provers can make different choices.

**Theorem.** Fix the [transaction input](#transaction-input) and [accelerators](Scalar.md#accelerator). If two [claims](#claim) are [accepted](#acceptance), then the claims agree or there are distinct byte strings x and y with Keccak(x) = Keccak(y). The [proof for fixed witnesses](../ZoltraakEVM/Integration/Roots.lean#L34-L39) obtains x from the first witness and y from the second. The [public theorem](../ZoltraakEVM/Integration/Roots.lean#L41-L51) hides the witnesses. Neither theorem assumes injectivity.

## Transaction input

The [transaction input](../ZoltraakEVM/ZkEvm/EVM/Roots/Opening.lean#L10-L20) specifies the initial state root, the block and transaction [environment](../ZoltraakEVM/ZkEvm/EVM/State.lean#L75-L87), sender, target, amount, available gas, input bytes, call or creation mode and initial warm sets. The initial state is the checkpoint **after admission and before reversible message effects**. The caller supplies the target even for creation.

[Entry](../ZoltraakEVM/ZkEvm/EVM/Roots/Opening.lean#L66-L101) resolves code or delegation, selects bytecode or native dispatch, prepares the initial frame and checks the reversible transfer. For creation it checks occupancy, starts a fresh storage generation and executes the input as initcode.

## Claim

The [claim](../ZoltraakEVM/ZkEvm/EVM/Roots/Transaction.lean#L9-L11) consists of the [result](../ZoltraakEVM/ZkEvm/EVM/State.lean#L270-L278) and final state root. The result records success, revert or fault, remaining gas and output length. Logs and output bytes are outside this public tuple.

## State root

A [state root](../ZoltraakEVM/ZkEvm/EVM/Roots/Codec.lean#L99-L143) is the Keccak digest of the RLP encoding of the account trie root. The empty trie uses Keccak of the single byte 0x80. Each account contains a storage trie root. Both tries use [64-nibble paths](../ZoltraakEVM/ZkEvm/EVM/Roots/Codec.lean#L11-L38).

| Trie | Path before splitting into nibbles | Leaf value |
|---|---|---|
| Accounts | Keccak of the 20-byte address | RLP of nonce, balance, storage root and code hash |
| Storage of one account | Keccak of the 32-byte slot key | RLP of the nonzero word in minimal big-endian encoding. Zero deletes the leaf |

An [opening](../ZoltraakEVM/ZkEvm/EVM/Roots/Trie.lean#L9-L41) follows the path through branches, extensions and leaves. It can establish absence at an empty child or a mismatching path. A child encoding shorter than 32 bytes occurs inline. Otherwise the parent gives its digest. The [opening evidence](../ZoltraakEVM/ZkEvm/EVM/Roots/Proof.lean#L14-L46) supplies the bytes for each requested digest. The same rule binds code to the account's code hash.

## Witness

The [witness](../ZoltraakEVM/ZkEvm/EVM/Roots/Transaction.lean#L13-L24) contains opening evidence, the entry data, a finite [declaration](Scalar.md#declaration) for each covered cell and the final [cursor](Scalar.md#cursor). The [initial value](../ZoltraakEVM/ZkEvm/EVM/Roots/Opening.lean#L138-L171) depends on the cell.

* Account headers reflect the reversible effects at [entry](#transaction-input). Original and generation-zero storage read the same [opening](#state-root). A new generation starts empty.
* Code IDs for old images depend on their hashes. The initcode ID and fresh IDs occupy a separate range. Raw code words and masked instruction words use one index for each opened image.
* Warmth starts from the supplied sets. Transient storage, the refund counter and log count start at zero. Scratch cells start empty.

[Occupancy](../ZoltraakEVM/ZkEvm/EVM/Scalar/Journal.lean#L59-L102) usually needs only the nonce, code and comparison of the storage root with the empty root. For a code-free, zero-nonce owner with existing storage, changing the number of occupied slots can affect a later creation check. The first such change can require [counting all leaves](../ZoltraakEVM/ZkEvm/EVM/Roots/Opening.lean#L55-L64) of that storage trie. The header then carries the exact count.

## Acceptance

[Acceptance](../ZoltraakEVM/Integration/Roots.lean#L10-L23) requires both the scalar AbstractPermCS program and three [authentication conditions](../ZoltraakEVM/ZkEvm/EVM/Roots/Transaction.lean#L19-L24) on the same witness. Entry must follow from the transaction input. Each declared initial value must have an opening. Applying the [commit procedure](#commit) to the declared endpoints must yield the claimed final root.

The [executable authenticator](../ZoltraakEVM/ZkEvm/EVM/Roots/Cache.lean#L91-L119) indexes preimages once. During initialization it [reuses](../ZoltraakEVM/ZkEvm/EVM/Roots/Cache.lean#L38-L86) account openings by address, slot openings by storage root and key, and indexed code by ID. Each cache entry carries a proof of the original opening. [Soundness](../ZoltraakEVM/Integration/Roots.lean#L25-L32) is unconditional. [Completeness for the same evidence](../ZoltraakEVM/ZkEvm/EVM/Roots/Completeness.lean#L98-L108) holds when that finite dictionary contains no collision.

## Commit

On [revert or fault](../ZoltraakEVM/ZkEvm/EVM/Roots/Transaction.lean#L32-L37) the final root equals the initial root. No final trie traversal is required. Reads made inside reverted calls still need openings.

On success, [collect changes](../ZoltraakEVM/ZkEvm/EVM/Roots/Delta.lean#L48-L87) by comparing initial and final declarations. Keep changed account headers, destruction markers and persistent slots. Include the [entry effects](../ZoltraakEVM/ZkEvm/EVM/Roots/Commit.lean#L17-L38), which precede the first opcode. Group by owner, discard superseded storage generations and delete marked accounts. [Update each storage trie](../ZoltraakEVM/ZkEvm/EVM/Roots/Commit.lean#L57-L97) before encoding the corresponding account. A zero-value call with no persistent changes [keeps the initial root](../ZoltraakEVM/ZkEvm/EVM/Roots/Commit.lean#L110-L119).

A [batch update](../ZoltraakEVM/ZkEvm/EVM/Roots/Trie.lean#L93-L137) partitions edits by the next nibble at each shared prefix. Unchanged children retain their references. When deletion leaves a single child, [path compression](../ZoltraakEVM/ZkEvm/EVM/Roots/Trie.lean#L60-L73) can require opening that child's head. A single replacement or deletion at a matching leaf skips its whole suffix.

## Proof of determinism

1. Without a collision between the two witnesses, [equal digest requests have equal replies](../ZoltraakEVM/ZkEvm/EVM/Roots/Proof.lean#L34-L46). This fixes entry and every initial value declared by both witnesses.
2. [Replay](../ZoltraakEVM/ZkEvm/EVM/Roots/Replay.lean#L52-L63) embeds both executions into one store on the union of their declared keys. Each execution accesses only its declared keys. Deterministic control fixes the entire sequence of scalar accesses, the result and the final cursor.
3. The [frame argument](../ZoltraakEVM/ZkEvm/EVM/Roots/Delta.lean#L11-L28) shows that every cell either remains unchanged on both sides or agrees at both endpoints. This fixes the [ordered persistent changes](../ZoltraakEVM/ZkEvm/EVM/Roots/Delta.lean#L119-L136) and any freshly deployed code digest.
4. Both executions now run the [same commit procedure](../ZoltraakEVM/ZkEvm/EVM/Roots/Commit.lean#L99-L103). The digest argument applies again, giving [agreement](../ZoltraakEVM/ZkEvm/EVM/Roots/Transaction.lean#L43-L69) on the final root.

## Scope

The authenticated relation wraps the [scalar program](Scalar.md). Its private declarations are public packets of that inner program. The trie authenticator runs alongside it. The [current lowering](Fixed.md#ledger) brings trie verification into the program using rolling single-key updates. The theorem concerns the defined message execution with fixed accelerator functions. It leaves transaction admission, fee and refund settlement, equivalence to Jaune, and validation of the trie algorithm against an independent Ethereum specification open.

[IR reference](README.md) · [Scalar lowering](Scalar.md)
