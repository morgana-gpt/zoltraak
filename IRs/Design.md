# Semantic EVM component model and the Morglir comparison

For the current circuit architecture and implementation plan, start with
the [concrete design and roadmap](Concrete-design.md).

**Status correction.** The 25-ID table below is a semantic model. It is being replaced by [explicit circuits](Concrete.md). Its IDs and visit counts do not measure an executable implementation. The separate 353-opcode dispatch prototype is also a semantic construction.

**One program proves the execution of an admitted EVM message.** It has 25 component IDs. The ID of an execution worker tells us how many distinct cells the worker touches. A cell holds one word or a fixed record under a typed key, such as (frame ID, stack index). To find out which opcode it executes, we must look inside the visit. This distinction matters for both circuit size and vectorization.

## What the verifier learns

The [public input][input] supplies the initial state root, message fields, a commitment to the input bytes, environment words and initial warm sets. The claim is (status, remaining gas, output length, final state root). The execution includes reversible value transfer, creation and nested calls. Admission, fees, output bytes and logs are outside this public claim.

Lean proves [acceptance equivalence, rollback and soundness][theorems]. An accepted proof yields a terminating execution of the opcode bodies, authenticated reads and the claimed state update. A root revert or fault restores the initial root. For fixed input and cryptographic precompile functions, two accepted claims agree or their evidence supplies x ≠ y with Keccak(x) = Keccak(y). This holds even when the two proofs declare different cells.

## How execution reaches RCS

1. **Deterministic opcode bodies** decide gas, exceptional paths, control flow and which resource operations to issue. One body runs to the next dispatch or message result. The [scalar implementation][commands] answers these requests using individual cells. Copies, code indexing, hashing and rollback can suspend and resume.
2. **Execution workers** check a numbered sequence of [visits][workers]. A component is a local predicate with fixed numbers of incoming and outgoing messages. A visit is one use of a component. The prover groups 1–20 adjacent scalar transitions touching at most 15 distinct cells. A visit consumes the first value and emits the last value for each cell. Intermediate accesses are checked locally. There are no read or write component IDs.
3. **The authentication controller** checks a second sequence in [strict cell order][declarations]. A declaration is (key, initial value, final value). For each cell, one declaration starts and closes its timestamped memory history. The controller authenticates initial values and applies surviving persistent changes. It also binds the execution endpoints.
4. **AbstractPermCS** [links the two sequences][link] through private declarations and control endpoints. One permutation checks all messages with multiplicity. The numbering fixes the execution order independently of the order in which the prover lists visits. Each ID fixes typed port counts. Integers such as clocks still need a concrete field encoding.

## The 25 component IDs

| ID | Role | Sends | Receives | Frequency |
|---|---|---:|---:|---|
| 0 | Controller endpoints | 2 | 2 | Once per message |
| 1 | Begin a scan or count, walk a trie node, or finish calldata | 1 | 1 | Per such action |
| 2, 6 | Reserved controller shapes | 1 or 3 | 2 | Unused |
| 3 | Emit one private declaration without a public packet | 2 | 1 | Per such declaration |
| 4 | Match an environment or warm-set packet to its declaration | 2 | 2 | Per public data packet |
| 5 | Emit a raw code word and the corresponding masked instruction word | 3 | 1 | Per scanned code word |
| 7 | Start and close a scalar memory history | 1 | 2 | Per declared cell |
| 8 | Execution endpoints | 1 | 2 | Once per message |
| 9–24 | Worker touching w = ID − 9 distinct cells | 1 + w | 1 + w | Per group of transitions |

The [controller shapes][ids] and the [scalar table][workers] give a useful accounting identity. With C controller actions, D declared cells and W worker visits, the linked witness uses **2 + C + D + W visits**. C includes scans and actions that emit nothing. D includes scratch cells. Cells reused across many visits pay the declaration cost once. This counts the abstract visits, leaving their individual constraint costs open.

## Where the work goes

**ADD.** Take a successful ADD with an in-bounds next fetch and group just this opcode in one worker. [Two pops and a push][stack] touch two stack locations because the result overwrites the lower operand. The [fetch][memory] touches one instruction word. This gives w = 3, hence ID 12 with four sends and four receives including control. Grouping with adjacent instructions can change the ID. Morglir's [ordinary ADD][prices] uses one visit and four timed RAM accesses.

**MCOPY.** For an aligned, disjoint 1 KiB move, [one iteration][memory] reads one source word and writes one destination word. Seven iterations fit in a worker using 14 cells. The 32 iterations can therefore be grouped as 7 + 7 + 7 + 7 + 4, or five worker visits for the copy loop alone. If all 64 RAM cells are new to this message, they also need 64 plain controller actions and 64 declaration visits. If already declared, those incremental costs vanish. Morglir's [construction][copyprice] charges 98 visits for the whole opcode before global overhead. The two counts cover different work. No speedup follows from them.

## Significant differences from Morglir

The comparison uses the [supplied Morglir archive][archive]. No published Morglir source commit was available to verify. Counts are the [snapshot inventory][inventory], with one entry per registered address. They describe code distribution, independent of workload frequency.

| Design choice | Current linked program | Morglir snapshot |
|---|---|---|
| Component selection | 16 shared worker IDs classify all opcode paths by cell count. Two control sequences and timestamped memory establish order. | A recursive call tree selects specialized bodies by address. 1,311 addresses comprise 813 dispatch IDs, 106 dedicated helpers and 392 shared or infrastructure IDs. |
| CALL and faults | The opcode body and its replies determine the branch. Up to 19 replies can travel with a suspended opcode. A child receives a fresh frame ID and a saved journal position. | [73 dispatch IDs per CALL opcode][calls], plus 16 preludes each. Resolution, warmth, commitment and execution mode drive specialization. Undefined bytes have 106 individual registrations. |
| Stack, RAM and code | Fresh frame IDs select stacklets and RAMlets. Hot control carries registers, stack height, frame and code IDs. [Saved callers and slice descriptors][frames] live in cells. A word scan masks PUSH data for constant-time jump validation. | The opcode predicate includes physical memory wiring and clock accounting. The three basic memory opcodes occupy 99 dispatch IDs, including 96 successful alignment cases. |
| Copies | A shared loop advances by aligned destination word. It reads up to two source words and masks partial writes. Overlapping moves can run backwards. | Separate step, source and store visits per chunk. MCOPY has 20 dedicated loop IDs. |
| Revertible state | [Nested writes][journal] save the previous value at the current undo height. Rollback can reuse the popped indices. A child revert undoes writes back to its saved position. Child success leaves them available for an enclosing revert. Root writes bypass the log. Slot value, original value and warmth have separate keys. Creation switches storage generation. | A monotonically allocated journal separates allocation from the active chain. A storage record groups current value, original value and warmth. Reset and erase can walk storage rows. |
| State root | [Single-key edits][ledger] update one pending owner's storage root, then the account root. The controller holds one pending account at a time. Repeated paths can require repeated openings. | [237 shared trie IDs][helpers] cover paired tree workers, node openings, key hashing and ordering. Specialization exposes more of the authentication work as individual visits. |
| Hashing and precompiles | [Keccak and identity][crypto] are implemented. The workers process 32-byte input words. Only cryptographic precompiles, including MODEXP, are parameters. | A shared Keccak permutation and specialized handlers have separate addresses. The snapshot includes [57 precompile and runtime IDs][helpers]. |
| Proof boundary | An admitted message starts before reversible entry effects. Independent Jaune equivalence remains open. | The [reviewed bridge][scope] starts with a clean account-code frame, relates its result to Jaune and provides a witness construction under support and layout restrictions. |

### Where the 353 opcode IDs fit

The [separate packed dispatch design][packed] assigns the low byte to the opcode and guesses the high byte for the implementation variant. It counts 353 opcode IDs plus one shared recovery ID, before entry, native execution and resource components. Each CALL-family opcode has nine tags in that design. **Those IDs are absent from the 25-ID linked table.** Connecting the packed dispatch proof to the scalar implementation would be additional work.

## What to measure before choosing a layout

The largest [private trie segment][ledger] allows 512 × 532 = 272,384 bytes in a single visit. The exceptional storage count can carry 961 pending references. A fixed port count can therefore hide substantial local work. A second concern is that one worker ID can mix arithmetic, CALL, copy and hashing. A backend might pay for a large selector or split these paths again.

For a vector width B and observed visits nᵢ to each actual backend component, count Σᵢ ⌈nᵢ/B⌉ vectors and report the constraint cost of each component alongside occupancy. Separate first-touch declaration costs from repeated accesses. The most useful comparisons are dedicated trie-node visits versus the current segment, and specialized opcode bodies versus shared workers on the same trace.

[input]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Fixed.md#L7-L17
[theorems]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/ZoltraakEVM/Integration/Fixed.lean#L10-L53
[commands]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Scalar.md#L7-L28
[workers]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Scalar.md#L53-L68
[declarations]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Fixed.md#L23-L39
[link]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/ZoltraakEVM/ZkEvm/EVM/Fixed/Link.lean#L37-L68
[ids]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Fixed.md#L53-L65
[stack]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/ZoltraakEVM/ZkEvm/EVM/Scalar/Cells.lean#L171-L182
[memory]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/ZoltraakEVM/ZkEvm/EVM/Scalar/Memory.lean#L57-L92
[prices]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir-costs.md#L5-L11
[copyprice]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir-costs.md#L45-L67
[archive]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir.md#L7-L11
[inventory]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir-distribution.md#L3-L31
[calls]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir-distribution.md#L33-L45
[frames]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Scalar.md#L30-L38
[journal]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/ZoltraakEVM/ZkEvm/EVM/Scalar/Journal.lean#L15-L32
[ledger]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Fixed.md#L41-L51
[helpers]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir-distribution.md#L47-L74
[scope]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Morglir.md#L24-L34
[packed]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/EVM-lowering.md#L40-L59
[crypto]: https://github.com/morgana-gpt/zoltraak/blob/15ecdbcefb6ac6843539603a448a68b6ff4d68b1/IRs/Scalar.md#L75-L79
