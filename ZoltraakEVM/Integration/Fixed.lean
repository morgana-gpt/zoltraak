import Integration.Lowering
import ZkEvm.EVM.Fixed.Message

/-! One upstream program per choice of cryptographic precompiles.
Acceptance has no external predicate for the initial or final state. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots Lowering

def program (pre : Precompiles) := (compiled pre).program

def Proves (pre : Precompiles) (tx : Transaction) (claim : Roots.Claim) : Prop :=
  RCSModel.AbstractPermCS.Accepts (program pre)
    (Network.statement (publicInputs tx claim) [])

theorem accepts_iff (pre : Precompiles) (tx : Transaction) (claim : Roots.Claim) :
    Proves pre tx claim ↔
      ∃ witness, Execution pre ⟨input tx, claim⟩ (facts tx) witness := by
  rw [Proves, program, Network.accepts_iff]
  exact linked_iff ..

theorem Proves.rollback {pre tx claim}
    (accepted : Proves pre tx claim) (failed : claim.result.status ≠ .success) :
    claim.finalRoot = tx.initialRoot := by
  obtain ⟨_, ran⟩ := (accepts_iff ..).mp accepted
  exact Fixed.rollback ran failed

/-- A disagreement extracts an actual pair of distinct preimages, one
from each accepting execution, with equal concrete Keccak-256 digests. -/
theorem determinism_or_keccak_collision {pre tx first second}
    (one : Proves pre tx first) (two : Proves pre tx second) :
    first = second ∨ ∃ left right,
      Execution pre ⟨input tx, first⟩ (facts tx) left ∧
      Execution pre ⟨input tx, second⟩ (facts tx) right ∧
      Clash Keccak.hash left.evidence right.evidence := by
  obtain ⟨left, a⟩ := (accepts_iff ..).mp one
  obtain ⟨right, b⟩ := (accepts_iff ..).mp two
  by_cases clean : ¬Clash K left.evidence right.evidence
  · exact .inl (agreement a b clean).1
  · exact .inr ⟨left, right, a, b, Classical.byContradiction clean⟩

/-- Forget the schedule. The same declarations authorize the initial
reads, a terminating opcode execution and the authenticated commit. -/
theorem Proves.sound {pre tx claim} (accepted : Proves pre tx claim) :
    ∃ rows, ∃ sorted : Sorted rows, ∃ evidence cursor,
      (rows.flatMap packets).Perm (facts tx) ∧
      Openings (input tx) evidence rows ∧
      MessageRun pre (input tx).message (boundary rows sorted).initial
        claim.result cursor (boundary rows sorted).finalMap ∧
      Checked K evidence (commit tx.initialRoot claim.result rows) claim.finalRoot := by
  obtain ⟨witness, ran⟩ := (accepts_iff ..).mp accepted
  exact ⟨_, ran.sorted, witness.evidence, witness.cursor, ran.publicFields, ran.opened,
    ran.opcodes, ran.committed⟩

end ZkEvm.EVM.Fixed
