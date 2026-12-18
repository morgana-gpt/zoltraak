# Complete real contract-message proof and occupancy

The actual transaction 0 of Ethereum block 18,884,864 now has a complete
admitted-message proof accepted by the old single-tiling/Rs64 verifier.
It covers all 4,821 opcode steps, all 12 child calls and returns, seven logs,
storage history and the P0→Q0 message-root boundary. There are no remaining
private packet endpoints. The independently assembled public claim contains
status 0, 54,021 unused execution gas and raw refund 5,600.

This proves the existing 897-component message circuit. Signed-transaction
preparation, fee settlement, the restricted Shanghai compatibility domain and
full-block composition remain separate obligations. The guarded 898-component
replay is the next compatibility gate. This message uses no native precompile.

## Actual component occupancy

The witness contains 21,062 component visits across 194 active definitions,
795,447 source words, 1,189 Keccak permutations and 71 wide products.
[Active components](active-components.csv) lists every visited definition;
[all components](all-components.csv) also includes unused definitions.

| Cumulative visit threshold | Active definitions | Retained row-pack capacity | Share |
| --- | ---: | ---: | ---: |
| 1 | 22 | 6,906 | 2.18% |
| 4 | 38 | 20,878 | 6.58% |
| 16 | 93 | 77,237 | 24.36% |
| 64 | 135 | 105,341 | 33.22% |

Thus 38 definitions have fewer than five visits, but together account for
6.58% of the retained Boolean row-pack capacity of this message. Definition
counts alone overstate this particular tail. This is one real contract
message, not whole-block occupancy or a worst-case visit-once experiment.

For a component with n visits and G retained Boolean rows, its retained pack
capacity is G × ceil(n/64). One pack holds one Boolean row across 64 instance
slots. This message has 317,118 retained packs, including 1,791 all-zero packs
inside retained rows; 315,327 packs have nonzero A/B/C data. Retained capacity
is 20,295,552 scalar slots: 13,966,388 live visit slots and 6,329,164 padding
slots, or 31.18% padding. A live slot may still contain zero A/B/C values.
These counts are not execution-time estimates: matrix, permutation, special
components and commitment work have other costs.

## Complete proof gate

Four native/Rayon workers, native CPU/PCLMUL compilation, 24 GiB address-space
cap. Both attached processes exited successfully and were reaped.

| Phase | Single observed time |
| --- | ---: |
| Verifier-key construction | 18,974.6 ms |
| Pack existing frames | 5.67 ms |
| Complete proof | 771.91 ms |
| Verification | 180.67 ms |

The accepted proof is 244,465 bytes. Changing the public statement makes the
same proof fail verification. The one-message aggregate statement equals the
single-message statement exactly; no native checks remain pending.

These are a single correctness gate, not warmed benchmark medians or an
IOP-only breakdown. Proof time includes commitment/PCS and excludes witness
generation, verifier-key construction and verification. It cannot be used
as full signed-transaction or block gas/s. Peak proof-gate RSS was 2,968,672 KiB.

## Reproduction and provenance

[Witness manifest](witness-manifest.json), [proof manifest](proof-manifest.json),
[proof report](proof-report.json), [public claim](claim.json) and
[summary](summary.json) record exact source/input/output hashes and limits.
The large physical frames, replay recipe and proof remain in the artifact
directories recorded there. Frozen runtime source is
`40975fb1eab0be883f924073c25b926482462bd1`; generation source is
`a8db2525b46592607204f39627e00d7f24adadb1`; proof-driver source is
`f17dff2b12d6687c3325ee91679a751d9001e90d`.

Use [tx0_prefix_run.py](../tx0_prefix_run.py) with `--require-closed-message`
and the seven recorded inputs. Then [tx0_proof_run.py](../tx0_proof_run.py)
requires that completed generation manifest and exact closed witness, checks
the frozen libraries, and compiles only the proof driver. It does not rebuild
the backend. The profile explicitly selects `BooleanBackend::Rs64`.
