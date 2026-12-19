# Osaka fork scope of the execution circuits

The base execution RCS targets Osaka. The historical block 18,884,864 pilot
uses a separate restricted Shanghai key. That benchmark specialization does
not change the base target. No benchmark-fixture migration was requested.

This is a focused source audit of the opcode, native, lifecycle and admission
interfaces. It found no dependency on a later-fork opcode or an obsolete EOF
execution model in the reviewed paths. It is not a complete Osaka conformance
proof or a claim that all transaction/block validation is implemented.

## Concrete execution rules checked

This table describes current source definitions. The fixed performance-pilot
key uses a cached 855-definition Lean export plus 42 Rust definitions and the
appended ECRECOVER worker. That cache predates the later MODEXP append: MODEXP
code exists in the checkout but is not linked into that key. Its native routes
are the bounded ECRECOVER worker, SHA256, RIPEMD160, identity and BLAKE2.
[Exact fixed-key inventory and checked historical domain](Original-EVM-fixed-key-historical-overlap.md).

| Area | Actual source and scope |
| --- | --- |
| Opcode dispatch | Membership comes from the declared EVM opcode profile; undefined bytes go to fault. No EOF/Amsterdam execution family was found. [Dispatch mask](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L12-L17). |
| CLZ | Opcode 0x1E counts leading zeros in a 256-bit word at five gas. [Concrete circuit](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/Words.lean#L85-L89), [final EIP-7939](https://eips.ethereum.org/EIPS/eip-7939). |
| Native registry | Full-address predicate recognizes 1–17 and 0x100. Recognition is separate from implementing each native operation. [Predicate](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L22-L27). |
| MODEXP source (not linked in the pilot key) | All three lengths are capped at 1,024 bytes. The quote uses minimum 500, complexity 16 for maximum length ≤32 and otherwise 2 × ceil(maximum length/8)², with the long-exponent factor 16. [Cap](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/ModexpPrecompile.lean#L99-L118), [quote](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/ModexpPrecompile.lean#L122-L179), [EIP-7823](https://eips.ethereum.org/EIPS/eip-7823), [EIP-7883](https://eips.ethereum.org/EIPS/eip-7883). |
| Delegation | Resolves one authenticated delegation destination, applies the access charge and treats delegated native destinations as empty code. Authorization processing is a separate admission obligation. [Resolver](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L159-L217), [EIP-7702](https://eips.ethereum.org/EIPS/eip-7702). |
| SELFDESTRUCT | Destruction depends on creation in the current transaction; self-beneficiary balance handling and no refund follow that distinction. Complete lifecycle initialization/rollback must still be linked. [Decisions](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/SelfDestruct.lean#L41-L73), [EIP-6780](https://eips.ethereum.org/EIPS/eip-6780). |

## Coverage and composition still required

Native registry coverage is broader than executable native-handler coverage.
P256, BLS, BN254 and KZG handlers remain missing in the original component
set. P256's final Osaka price is 6,900; recognizing address 0x100 does not
implement that operation or price. The appended ECRECOVER success worker
covers a bounded input/output domain with an explicit outer cryptographic
check. These are implementation/cryptographic obligations, rather than a
discovered use of an operation unavailable in Osaka.
[Final P256 rule](https://eips.ethereum.org/EIPS/eip-7951),
[original worker library](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/Circuit/Library.lean#L51-L80),
[Rust tail](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/src/programs/evm/circuit.rs#L434-L463).

The old message circuit starts from an admitted message, rather than a raw
signed transaction. Public-input normalization explicitly does not validate
the transaction. A separate bounded historical wrapper now passes all 30
signed type-0/1/2 transactions, forward fees/state, complete receipts/bloom,
withdrawals and the final state root for the pinned block.
[Actual historical gate](../benchmarks/real-transactions/outer-all30-v1/README.md).
That result does not complete general Osaka admission. The newer word DSL
has the inclusive 2²⁴ transaction gas
cap and calldata-floor admission arithmetic, but that does not install a
complete signed-transaction/authorization/fee/block wrapper around the old
message proof. A 32-bit internal execution-gas field does not replace the
transaction admission cap. Applying the calldata floor after refunds remains
transaction-settlement work; the checked byte-bound header caller is type 2
and does not implement type-4 authorization processing.
[Message-input scope](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/src/programs/evm/admitted_message.rs#L1-L3),
[word-DSL cap and floor](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/ZoltraakEVM/ZkEvm/WordDsl/TransactionHeader.lean#L65-L105).

The [historical host harness](https://github.com/morgana-gpt/zoltraak/blob/c08f4061ff7eb479c6ccac0980a00a7cf26e4b17/tools/rsp-offline-replay/src/main.rs#L369-L395)
is explicitly Shanghai. It does not select the Lean/RCS opcode semantics
described above. Historical host replay, actual component witnesses and
complete message proofs retain their stated scopes.
