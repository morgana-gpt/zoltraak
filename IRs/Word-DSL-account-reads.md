# Direct account-read opcodes

## Level and current scope

This is a direct [Word DSL component family](Word-DSL.md#component-and-visit). Its instructions lower to the existing fixed chiplets; stack, code, context, account and warmth accesses are inline [resource ports](Word-DSL.md#outputs-resource-ports-and-calls). No native account-lookup predicate, separate read component or new chiplet is introduced.

Ten source bodies pass Lean typechecking, export and fixed-registry image compilation. One complete conditional provider-backed proof accepts all ten bodies over 16 scenarios and 18 client visits. Twelve generated false proofs and twelve native guards reject. This ten-body checkpoint does not claim EVM equivalence, authenticated account initialization or EXTCODECOPY. The [four completed-next-fault bodies](Word-DSL-account-next-fault.md) are a separately validated extension.

## Definition 1. Account record

For a 160-bit address a, the [account profile](Word-DSL-account-declarations.md#level-and-fixed-keys) uses kind 16 and block scope zero. Key 0 stores balance as four little-endian 64-bit limbs; key 1 stores the 256-bit code hash. Key 2 stores nonce, code owner, packed code length/existence and persistent epoch. Its code length is the checked low-32-bit view; the account-admission boundary is responsible for code-length bounds and code-object coherence.

The [storage context](Word-DSL-storage.md#definition-2-storage-context) supplies the current storage owner and transaction scope. Account records use block scope zero independently of that owner's persistent epoch. Account warmth uses kind 14, the target address and the current transaction scope, with canonical value zero or one.

## Definition 2. Result function

For the three address-taking opcodes, a is the low 160 bits of the actual authenticated 256-bit stack operand. The remaining 96 bits are ignored. Let B(a), N(a), L(a) and H(a) denote the balance, nonce, code length and code hash from the [account record](#definition-1-account-record). Define empty(a) by B(a) = 0 ∧ N(a) = 0 ∧ L(a) = 0.

| Opcode | Stack result |
|---|---|
| BALANCE (0x31) | B(a) |
| EXTCODESIZE (0x3B) | L(a), zero-extended to 256 bits |
| EXTCODEHASH (0x3F) | Zero when empty(a); otherwise H(a) |
| SELFBALANCE (0x47) | Balance of the current storage owner |

The empty-account rule and address truncation follow [EIP-1052](https://eips.ethereum.org/EIPS/eip-1052#specification). A funded or nonce-bearing account with empty code returns its actual empty-code hash; the existence bit alone does not decide this result. The exact OR over all balance limbs, nonce and code length prevents equal nonzero limbs from cancelling.

## Definition 3. Successful transition

Let G be remaining gas, h stack height, t the opcode timestamp and p the already-cached successor byte address. The address-taking opcodes require 1 ≤ h ≤ 1024, replace stack cell h−1 with the [result](#definition-2-result-function), and keep h unchanged. SELFBALANCE requires h < 1024, authenticates the previous destination cell h and pushes its result there.

Address-taking access costs are 100 for warm and 2600 for cold accounts, following [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929#storage-read-changes). SELFBALANCE costs 5 and does not access warmth, following [EIP-1884](https://eips.ethereum.org/EIPS/eip-1884#specification). Each successful body requires sufficient G and immediately subtracts the complete cost. Paid memory is unchanged. The body advances t and p by one and fetches the actual successor byte from the current code history, using the shared stack-step convention.

Account, storage-context and code reads preserve their payloads and strictly advance their history timestamps; stack changes are those in this definition. Cold successful access changes warmth from zero to one and appends exactly one kind-14 undo record at the owned journal head. Its owner is a and its scope is the transaction scope. Warm access and SELFBALANCE append no record.

The [successful source constructor](https://github.com/morgana-gpt/zoltraak/blob/09188e55e668758adab45ec2c246a7c8800a7136/ZoltraakEVM/ZkEvm/WordDsl/AccountReads.lean#L59-L132) reads only the account keys needed for the selected result: balance, metadata, or balance/metadata/hash respectively.

## Definition 4. Exceptional transition

Two source-fault bodies cover invalid stack bounds or insufficient minimum gas: one shared BALANCE/EXTCODESIZE/EXTCODEHASH body and one SELFBALANCE body. They read no resource histories and enter the shared fault dispatch with zero gas, unchanged stack height, paid memory and successor byte address p from [Definition 3](#definition-3-successful-transition), and an incremented timestamp.

The [shared account-access-gas body](https://github.com/morgana-gpt/zoltraak/blob/09188e55e668758adab45ec2c246a7c8800a7136/ZoltraakEVM/ZkEvm/WordDsl/AccountReads.lean#L134-L172) handles a valid address-taking stack with insufficient actual warm/cold price. It authenticates the stack operand, storage context and warmth, preserves their payloads, advances their timestamps, and enters shared fault with zero gas. It reads no account balance/metadata/hash, fetches no successor and appends no undo record.

A successful operation followed by an undefined successor must preserve that operation's actual effects before faulting. Such bodies are additional to these ten sources; the [validated extension](Word-DSL-account-next-fault.md) supplies them. An unmatched successor control alone is not claimed as a complete execution.

## Physical layout checkpoint

| Body | Primary words | Arithmetic image words | Resource receive/send pairs |
|---|---:|---:|---:|
| BALANCE warm / cold | 43 / 49 | 72 / 87 | 6 / 10 |
| EXTCODESIZE warm / cold | 44 / 50 | 78 / 93 | 6 / 10 |
| EXTCODEHASH warm / cold | 67 / 73 | 121 / 136 | 8 / 12 |
| SELFBALANCE | 38 | 56 | 5 |
| Shared address-taking source fault | 22 | 58 | 1 |
| SELFBALANCE source fault | 17 | 41 | 1 |
| Shared account-access-gas fault | 33 | 60 | 4 |

These are compiled layout counts, not component visits, Boolean rows or proof-time measurements. [Source compilation metadata](../benchmarks/word-chiplets/account-reads-source-validation.json) binds the exact source/export hashes. The historical source-only metadata is followed by the provider-backed proof checkpoint below.

## Conditional provider-backed proof checkpoint

The [exact fixture and boundaries](https://github.com/morgana-gpt/zoltraak/blob/de766e594dc56e756e77adf15a74ed6466b2ac0b/benchmarks/word-chiplets/account_reads_provider_check.rs#L160-L209) close current-account histories for seven owners, warmth in two transaction scopes, and one six-row journal declaration/head/triple chain. Actual cold-to-warm BALANCE and EXTCODESIZE control/stack/code chains end in STOP. Fault cases feed the actual shared fault. The accepted complete proof is 89,552 bytes.

[Proof provenance and cases](https://github.com/morgana-gpt/zoltraak/blob/377aef1dd47580bef48631702ab94646db514ba1/benchmarks/word-chiplets/account-reads-provider.metadata.json#L101-L148) cover absent/existing-empty/funded-empty/nonce-only/nonempty-code hashes, equal nonzero balance limbs, maximum balance and code size, ignored high address bits, static SELFBALANCE ownership and exact gas boundaries. A cold gas failure preserves warmth before a later cold success. Forged facts, values, scopes, journal state and missing/duplicated authority fail.

Admitted account/warm facts, the single journal authority, and control/stack/code/context snapshots remain explicit inputs. The proof does not derive initial warmth from a signed transaction or authenticate an MPT/state root. Its frozen runtime is source 7780152c65e3ca9e463449ac5ff0710b1a0b9e7c with all 92 linked-library hashes checked. [Metadata](../benchmarks/word-chiplets/account-reads-provider.metadata.json) binds source/export/proof hashes; full artifacts are retained outside Git.
