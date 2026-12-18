# First actual transaction message witness and Rs64 proof

The message is transaction 29 of Ethereum block 18,884,864: an empty-code
value transfer from the block fee recipient. Its input state is **after that
transaction's nonce increment and gas prepayment**, derived from the actual
preceding 29 transactions. The account balance is not the block-parent balance.
The message output state precedes gas refund and proposer-fee settlement.

The existing kernels and resource coordinators generated 1,720 visits across
76 active source components, 58,806 witness words and 106 Keccak permutations.
There are no opcode steps in this empty-code message. Local equations and the
complete private/public resource boundary passed; the proof then passed the
old single-tiling backend with the Rs64 Boolean profile.

The accepted proof is 200,033 bytes. Changed public input, trailing/truncated
proof data and a duplicate-run batch claim rejected. An altered old-root
transport frame still satisfied every local equation; its newly produced
197,097-byte proof was rejected by the verifier. This checks actual proof
closure rather than only the witness generator's predicates.
[Proof driver and negative gate](https://github.com/morgana-gpt/zoltraak/blob/e46dd02ee99e309b4876475f408096b417e56e4f/benchmarks/real-transactions/tx29_message_proof.rs#L15-L96).

The new aggregate API with one claim produces exactly the same statement as
the single-claim API and has one entry. This is not a positive multi-message
batch or a proof of transactions 0–28. The proof uses the original component
source and the reviewed empty-code subset; the separate restricted-Shanghai
key and native-receipt integration still need their own composition gates.

| Actual message geometry | Count |
|---|---:|
| Source witness bits | 3,763,584 |
| Scalar Boolean cells | 813,436 |
| Nominal row packs | 47,789 |
| Retained row-pack capacity | 33,250 |
| Nonzero retained packs | 33,245 |
| Nominal lane occupancy | 26.596% |
| Retained lane-capacity occupancy | 28.806% |
| Retained capacity in components visited fewer than 64 times | 86.427% |

These are one real message's component counts, not a block distribution.
[active-components.csv](active-components.csv) lists every visited definition;
[geometry-summary.json](geometry-summary.json) separates all eight explicit
matrix channels from the fixed Keccak receipt support. Donor-internal maps
are excluded from those counts.

Low visit counts are substantial in this message. The following cumulative
groups sum `retained_row_packs` from that CSV; the denominator is 33,250.
Components without Boolean rows contribute zero packs.

| Visits per component | Active definitions | Retained row-pack capacity | Share of total |
|---|---:|---:|---:|
| 1 | 22 | 5,500 | 16.5% |
| 1–4 | 35 | 17,026 | 51.2% |
| 1–16 | 45 | 19,128 | 57.5% |
| 1–64 | 73 | 28,737 | 86.4% |

For example, `trie_account_decode` has four visits and 5,085 retained packs;
`trie_account_value_distinct_leaf_leaf` has two visits and 2,127 retained packs.
The number of cold definitions alone misses this difference in area. These
capacity shares are not shares of proving time. This empty-code transfer
does not establish whether a block's combined visits fill the same components.
The same 35 definitions contribute 2,639 of 58,806 source witness words
(4.5%) and 710,459 of 9,919,523 explicit matrix-entry invocations (7.2%).
Pack capacity, witness size and linear work give different weights to this
tail; a timing claim requires the corresponding IOP measurement.

The single acceptance gate took 315 ms proving and 178 ms verifying, after
19.05 s key construction. There was no warmup or repeated performance study.
Witness generation, key construction and verification are outside prove_ms.
This is not a gas/s estimate or an IOP-only measurement.

The source program has 897 definitions plus one bridge entry and twelve
transport schemas. The fresh root library was compiled from published
40975fb1eab0be883f924073c25b926482462bd1 with its 91 unchanged frozen
dependencies; old frozen normalization was not used. Inputs, source, library,
driver, binary, witness and proof hashes are in the retained manifests/reports.
Proof/witness binaries remain outside Git under
`/home/codex/work/evm-message-proof-artifacts/block-path/tx29-proof-v1` and
`tx29-message-v1`.

Transaction signatures, preparation/fees, the preceding execution prefix and
withdrawals were checked by the separate host/accounting pipeline. They are
not inside this message proof. Full block witness generation and the composed
block verifier remain unfinished.
