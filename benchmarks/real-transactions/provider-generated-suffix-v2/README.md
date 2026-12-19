# Generated structural preimages for providers 25–29

The strict provider exporter previously retained only selected P/Q lookup
paths. An insertion in transaction 25 relocates an existing storage leaf into
an unselected sibling. Paired traversal still opens that sibling to establish
the unchanged frontier, so selected paths alone omit a required preimage.
[Original selected-path export](https://github.com/morgana-gpt/zoltraak/blob/47b1915b7aad47a6b78ecfdb6140930e809b8c6d/benchmarks/real-transactions/message_trie_inputs.py#L187-L216),
[frontier opening](https://github.com/morgana-gpt/zoltraak/blob/47b1915b7aad47a6b78ecfdb6140930e809b8c6d/src/programs/evm/trie_traversal.rs#L588-L610).

The concrete account is `0x98136266e83bfaad7342472e8b070fea069c3806`.
Its known old leaf `62fabd2e…37588dd` becomes child 1 of new branch
`600aadd0…fe824c6`, at storage nibble prefix `471`. Removing the consumed
leading nibble from the existing leaf path, preserving its exact value and
canonical-RLP encoding yields 46 bytes with Keccak
`83d82d8490b417b2beae94d62928852a061d91d6d1eca3eb86f033de4186232d`.
The revised strict reconstruction generates and exports those bytes; no
storage value, zero default or external resource endpoint is manufactured.

The producer now exports the sparse updater's retained generated-node pool
in addition to selected paths. Every additional record is checked for
canonical RLP, node arity and exact content hash. The existing updater and
all common account/trie/hash helpers remain byte-identical.
[Existing generated-node retention](https://github.com/morgana-gpt/zoltraak/blob/47b1915b7aad47a6b78ecfdb6140930e809b8c6d/benchmarks/real-transactions/reconstruct_state_root.py#L34-L55),
[new export predicate](https://github.com/morgana-gpt/zoltraak/blob/1600502030fbc6a6d86d7afc1f9dea5c199f622f/benchmarks/real-transactions/message_trie_inputs.py#L53-L72).

Augmentation independently reconstructs the original pinned prefix and P/Q
roots, checks every semantic field and input digest, preserves all original
provenance values/paths and requires every old node record unchanged. Only
`nodes`, `source_commit`, `helper_sha256` and the explicitly named new metadata
field `node_export` differ. Owners/clocks/account/slot/code/admission/outcome
data and the fixed source/key are unchanged.
[Augmentation checks](https://github.com/morgana-gpt/zoltraak/blob/1600502030fbc6a6d86d7afc1f9dea5c199f622f/benchmarks/real-transactions/message_trie_inputs.py#L75-L93),
[serial controller checks](https://github.com/morgana-gpt/zoltraak/blob/1600502030fbc6a6d86d7afc1f9dea5c199f622f/benchmarks/real-transactions/augment_message_provider_suffix.py#L71-L108).

Actual data preparation passed for transactions 25–29, adding respectively
1,212 / 1,236 / 1,294 / 1,319 / 1,343 preimages. The new full ordered
30-record inventory retains the original records 0–24 exactly and references
fresh suffix files. The original batch was not overwritten. Raw nodes/data
stay on HDD:

```
/home/codex/work/evm-message-proof-artifacts/block-path/message-provider-generated-suffix-v2/batch-report.json
SHA256 c45134f418f3684c0236c2c730c49706ce33254d9e51e019e0dec8567dc9b873
```

`summary.json` records old/new file pins, exact semantic-field digests,
per-transaction node counts, all source/helper pins and the missing-node
hash check. Python session 10101 exited zero; all five attached producer
children were reaped. Parent soft/hard address-space limits were 512 MiB /
4.5 GiB, with 4 GiB per serial child. The failed v1 run stopped before
producer execution because its inherited hard limit was too small; its
report remains preserved.

The dedicated `augment_message_provider_suffix.py` reproduces this bounded
suffix preparation from the fixed original batch report into a fresh HDD
directory. The historical all-30 controller retains its old producer pin;
it is not silently repointed to new source. No backend, core, main driver,
circuit key, witness or proof was changed or run by this data-preparation
task. Actual WG resume, complete proof closure and final outer checks remain
root-owned gates; these candidate preimages alone establish none of them.
