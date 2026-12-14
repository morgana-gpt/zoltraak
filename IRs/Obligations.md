# Theorem statements for the extended hierarchy

> This page covers the earlier sequential slice model. See [the current IR4](Core.md#ir4) and [lowering witnesses](Core.md#first-lowering) for the prototype.

The new definitions below have type `Prop` once their parameters are supplied. Lean checks each statement for well-formedness. **All eight remain unproved.** They introduce no axioms. The compiler and verifier do not assume these statements.

| Statement | Mathematical content |
|---|---|
| [Slices.SelectionCorrect](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L25-L41) | Given per-tag soundness, planner coverage and initial admissibility, a step at an admissible layout is legal exactly when an accepted variant leads to an admissible layout. |
| [Slices.Lifetime](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L180-L202) | At every command boundary with matching source and checked target histories, both visible descriptors denote the corresponding immutable lists. |
| [Slices.LoweringCorrect](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L164-L179) | An IR4 trace accepts exactly when some emission from that trace has an accepting IR3 bundle. |
| [Rollback.VisitBound](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L101-L109) | Each journal visit has at most four commands, three cell accesses and at most one transferred cell per Stacklet operation. |
| [Rollback.Accounting](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L88-L99) | Valid stack replay bounds the number of undos, determines the visit count and bounds data traffic by the price sum plus the initial potential minus the final potential. |
| [Rollback.LoweringCorrect](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L111-L112) | Scheduled IR2 acceptance is equivalent to IR3 acceptance for all programs. |
| [Slices.FusionCorrect](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L64-L76) | One tagged balance has the same acceptance condition as the control and service checks performed separately. |
| [Slices.Correct](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L78-L87) | For every valid implementation and claim, a legal source execution exists if and only if the compiled target admits a witness. |

The [IR2 to IR1 and IR1 to IR0 proofs](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L74-L100) remain applicable. The extended path changes the program presented to them. The [base program theorem](../ZoltraakEVM/ZkEvm/IR/Program.lean#L113-L115) remains available for the original language.

For a proof of the extended theorem, first establish lifetime preservation across entry, nested calls and all exits. Then use it to relate list reads to projected RAMlet reads in both directions. Separately, relate a complete restore schedule to the old journal expansion by splitting its top-window pop into single pops. Finally compose the two lowerings with the existing Stacklet and cell proofs, selection and fusion.

The result would concern finite traces. It would leave gas accounting for concrete opcode variants, bounded scheduling of prefix copies, external data authentication and physical RCS capacity as separate obligations.

[Process overview](README.md) · [Conformations](Conformations.md) · [Slices](IR4-lowering.md) · [Journal](IR3-lowering.md)
