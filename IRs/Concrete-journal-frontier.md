# Executable journal-head frontier

This implements the selected [journal chronology contract](https://github.com/morgana-gpt/zoltraak/blob/1ac228eb49650e33519ccf92cb1e97360b1fcf5e/IRs/Concrete-journal-head.md#L70-L142).
The logical journal head is the next append index H. Its owned packet is
`[21, run, frontier, H]`, with full 64-bit frontier and index values. It belongs
to the one admitted run; root admission creates `[21, run, 0, 0]`.
No head field is added to ordinary execution control.

## Observation and update

A component receives the complete head packet at its existing authenticated
operation clock c. The explicit scalar `previousJournalFrontier` is the packet's
frontier. `journalFrontierGuard previousJournalFrontier currentClock` requires
previousJournalFrontier ≤ c. A returning head packet has frontier c + 1 and the
existing computed H'. The component's existing checked next-clock expression
supplies this output; its overflow guard remains active.

Every head receiver appends exactly one scalar to its raw kernel argument
vector. Earlier argument positions and pure-call ABIs remain intact. Old
journal-value hints stay reserved and ignored; none is repurposed. There is no
compiler inference or host acceptance rule for the frontier.

An observation advances the frontier even when H' = H. In particular,
`call_entry_plain` consumes a genuine head packet, writes its H to child cold
field 0x112 and emits frontier c + 1. Its head interaction cannot cancel as an
identical pair. The resolved CALL packet still does not carry H; the explicit
head receive now authenticates the checkpoint independently.

Components with no head receive keep their arity. For example, successful CALL
return and empty CALL completion without a saved child checkpoint leave head
ownership untouched. All 50 components that do receive it enforce the comparison
without gating it on whether an append actually occurs.

## Rollback and retirement

The existing cursor `[9, run, nextClock, H, mark, frame]` and completion
`[8, run, frame, completionClock, mark]` retain their layouts. Nested failure at
clock c consumes the versioned head and starts rollback at c + 1. Each pop
advances the clock and decreases H. Its cleared journal cells retain the actual
new timestamp. The authorized join emits `[21, run, completionClock, mark]`.
The next parent head event may occur at that same completion clock, hence the
inclusive comparison on receive.

Root success consumes the versioned head with frontier ≤ result clock and
retires it. Root failure also checks that inequality and transfers the actual
H to terminal rollback. Its existing same-clock start remains: this metadata
transfer precedes the first pop in a fixed phase, and its root-only completion
never restores a head packet. No additional tick or component is introduced.

## Exact raw argument additions

Indices below count physical 64-bit carriers from zero. The listed slot is
appended after the complete old argument vector. The incoming H retains its
previous position, or its existing literal zero at a fresh root effect.
The complete per-name schema is [Concrete-journal-frontier-abi.csv](Concrete-journal-frontier-abi.csv). Its ID column refers to the retained 897-ID validation catalogue; integrate into a newer catalogue by component name.

| Components | Previous-frontier slot | Clock slot | Raw words before → after |
|---|---:|---:|---:|
| TSTORE normal/fault; cold SLOAD and SLOAD fault | 51 | 3 | 51 → 52 |
| Three SSTORE bodies | 71 | 3 | 71 → 72 |
| Cold BALANCE/EXTCODESIZE/EXTCODEHASH; shared account-read fault | 62 | 3 | 62 → 63 |
| Cold EXTCODECOPY within/grow/empty; EXTCODECOPY fault | 64 | 3 | 64 → 65 |
| Four successful SELFDESTRUCT bodies | 110 | 3 | 110 → 111 |
| Four LOG bodies | 96 | 3 | 96 → 97 |
| `call_resolve_target` | 73 | 2 | 73 → 74 |
| `call_resolve_delegate` | 63 | 2 | 63 → 64 |
| Seven entered/transfer/touched CALL entry bodies with head receives | 119 | 2 | 119 → 120 |
| `creation_creator_admit` | 53 | 2 | 53 → 54 |
| Five creation-target bodies | 155 | 2 | 155 → 156 |
| `creation_return_failure` | 29 | 2 | 29 → 30 |
| `creation_return_rejected` | 34 | 2 | 34 → 35 |
| `creation_return_install` | 77 | 76 | 77 → 78 |
| `root_creation_install` | 54 | 11 | 54 → 55 |
| `frame_call_return_failure` | 40 | 2 | 40 → 41 |
| `root_call_zero_touch` | 32 | 4 | 32 → 33 |
| Two distinct-value root CALL effect bodies | 42 | 4 | 42 → 43 |
| `root_create_birth_zero` | 32 | 4 | 32 → 33 |
| `root_create_birth_value` | 42 | 4 | 42 → 43 |
| `root_settle_success` | 12 | 2 | 12 → 13 |
| `root_settle_failure` | 10 | 2 | 10 → 11 |

The installation clocks are the authenticated loader completion fields, not
the earlier constructor halt clock. Root effect clocks are field 4 of the owned
prefix. Ordinary opcode clocks are field 3 of incoming execution control.

Three send-only endpoints append no scalar: `root_message_begin` emits literal
frontier zero; `frame_call_return_after_rollback` emits its existing completion
clock at input 16; `creation_return_after_rollback` uses input 12. The complete
focused export contains those 53 head definitions plus `revert_word`, whose
clear-on-pop behavior belongs to the preceding zero-tail change. Counts, names,
IDs, pure calls and hot-control shapes remain unchanged.

## Witness production and public boundary

`message_plan` forwards an explicit kernel input vector; it does not infer or
authenticate head state. Updated recipes append the previous frontier to each
receiving kernel. The existing component relation enforces the bound, and the
complete typed message closure authenticates which emitted packet it consumes.
No current maintained Rust coordinator independently parses head 21. Other
coordinators continue to use their existing copy, hash, account, auxiliary and
public-output interfaces.

A producer following actual packets reads frontier at position 2 and H at
position 3. It must withhold head availability while rollback owns its cursor
and restore it only from the actual join. Saved closing journal declarations
must reflect cleared popped values and their genuine timestamps. Sorting or
choosing a head in the host is witness generation, not a soundness premise.
The typed public input/output boundary gains no private head or cursor packet.

## Refinement statement and argument

The statement is `journal_head_refines_execution_order`: under a unique
admitted execution/continuation timeline, fresh authorized frame/checkpoint
ownership, one head origin and terminal sink, closed private carriers, initialized
journal declarations and nonwrapping clocks, every head receive equals the
logical head at that event on the timeline. CALL and CREATE save their specified
cuts of this trajectory; rollback removes its actual suffix. The precise
[assumptions and conclusions](https://github.com/morgana-gpt/zoltraak/blob/1ac228eb49650e33519ccf92cb1e97360b1fcf5e/IRs/Concrete-journal-head.md#L150-L202)
remain the refinement obligation.

Permutation matching gives a head path and possible cycles. A normal event
strictly raises the frontier because f ≤ c < c + 1. A returning nested rollback
segment also raises it; internal pops strictly progress and done/join phases
are acyclic. Root rollback terminates. Thus no additional carrier cycle remains.
The authenticated clock order identifies that path with the timeline's journal
events. Induction then establishes checkpoint provenance and the
[zero-tail representation invariant](Concrete-journal-zero.md#zero-tail-invariant).
This is a stated mathematical refinement argument, not a new Lean theorem or a
proof of the complete execution-timeline premise.

## Cost and execution evidence

Against the preceding zero-tail catalogue, the explicit guard adds 65 Boolean
rows, 450 Boolean terms and two frame words to each of the 50 receiving
components: 3,250 rows, 22,500 terms and 100 words in total. Existing head tuple
counts remain unchanged; each head tuple gains one field. No component ID,
lookup service or mandatory ordinary-opcode interaction is added.

Including the preceding clear-on-pop specialization, the net static reduction
against the retained pre-change catalogue is 14,222 rows, 58,479 terms and 1,121
frame words. The two SELFDESTRUCT transfer definitions use 6,829 and 6,633 rows;
the largest output span in the 897-ID validation catalogue remains 6,946. These
are compiled matrix/layout measurements, not proving-time claims.

Two retained complete nested messages close with their unchanged independent
claims and actual public boundaries. Three complete admitted CREATE messages
also close: runtime deployment, constructor REVERT and constructor fault. Two
additional ordinary-bytecode messages execute two real child reverts, with
storage/log rollback and reuse of the cleared slots. The zero-value variant
uses `call_entry_plain` twice and saves its checkpoint from the matched versioned
head despite leaving H unchanged. All use actual account/storage tries, code
manifests, input/auxiliary histories, declarations, settlement and public output.
No private protocol endpoint is accepted as public advice.

Normal local matrix executions additionally cover all 50 appended-input shapes,
including frontier equal to the current clock. These executions check the source
repair's interfaces; they are not a universal chronology proof. No counterexample
generation, source tests, example theorems or backend proofs are part of this pass.
