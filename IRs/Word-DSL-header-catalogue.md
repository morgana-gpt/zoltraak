# Canonical transaction-header source closure

This integration appends the smallest production closure of the checked
`type2_access_counted_data` callable to the existing 379-source word catalogue.
It adds 36 bodies, for 415 total, without changing any existing source,
physical layout or arithmetic image. Aggregate compilation and full canonical
replay are pending until their separate validation record is published.

| Exported family | Bodies | Role |
| --- | ---: | --- |
| RLP item header | 12 | Singleton/short/long forms and four checked alignments |
| Type-2 header sequence | 1 | Exact original signed-envelope field spans |
| Unsigned 64-bit byte view | 5 | Empty or four checked alignments for nonce/gas |
| Unsigned 256-bit byte view | 5 | Empty or four alignments for full fees/value/chain |
| Transaction fee/gas arithmetic | 1 | Decoded values and complete count arithmetic |
| Counted-data bridge | 1 | Actual byte-count completion bound to arithmetic |
| Byte-count protocol and prefix helper | 5 | Four owned job bodies plus one callable prefix helper |
| Type-2 access-list parser | 5 | Recursive list/entry/key receipts with exact progress |
| Strongest type-2 counted caller | 1 | Actual byte/list counts and the 17-word result |

The 32 callable-provider bodies are the transitive call closure of the
strongest root and the byte-count consumers. The other four records own the
existing request/cursor/completion protocol. All conformations of each reached
callable are retained; a conformation is not dropped merely because one fixture
does not visit it.

The three weaker standalone callers are not reached and are not exported:
`helper_type2_header_counted_data`, `helper_type2_nonce_gas_counted_data` and
`helper_type2_fee_value_counted_data`. Their Lean definitions remain construction
dependencies of the stronger source. This changes the public catalogue closure,
not any source operation or helper ABI.

The existing `declare_immutable_input_anchor`, `declare_immutable_input_1` and
`declare_immutable_input_16` objects are reused exactly. The header's standalone
export contains byte-for-byte-equivalent source records, including their named
roles. No duplicate provider is appended. Canonical histories still use actual
admitted namespace-2 input words, the existing 101/kind-2 facts and the existing
109/110 declaration cursor/demand. Owner freshness, exact admitted byte length
and readonly-client assumptions remain explicit admission obligations.

The [published access-count caller](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/ZoltraakEVM/ZkEvm/WordDsl/Type2AccessCounted.lean#L15-L47)
has no independent address/key count arguments. It binds the actual parser
receipt before the counted fee helper. The 17 returned words remain nine
fee/gas values, four value limbs and four chain limbs; full chain equality is
against explicit caller context. The
[recursive access parser](https://github.com/morgana-gpt/zoltraak/blob/ad71cedfd73c9f0ad5d8834191a32b71724309a2/ZoltraakEVM/ZkEvm/WordDsl/Type2AccessList.lean#L35-L114)
counts occurrences, including duplicates. It does not populate the initial
warm set.

This is conditional byte parsing/counting and fee arithmetic. Signature scalar
rules and recovery, authenticated chain/block configuration, account/state
eligibility, affordability and irreversible prepayment, root launch, warm-set
admission and settlement remain separate. The catalogue does not turn its
outputs into transaction-admission authority. No new chiplet, channel, schema
or runtime rule is introduced by this assembly.
