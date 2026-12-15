import Integration.Lowering
import ZkEvm.EVM.Scalar.Opcode

set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Lowering

variable (devices : Devices)

/-- The program depends only on the accelerator interface. Every opening
adds one declaration packet to the statement and no new component IDs. -/
def program := (OpenClient.compile (machine devices 15)).program

theorem fixed_boundary_iff (boundary : Boundary) (before after : Control) :
    RCSModel.AbstractPermCS.Accepts (program devices)
      (Network.statement (OpenClient.inputs boundary (before, after)) []) ↔
    ∃ pieces, Run (transition devices) (before, boundary.initial) pieces
      (after, boundary.finalMap) ∧ InlineMemory.covered boundary pieces.flatten := by
  rw [program, Network.accepts_iff, compile_iff]
  exact ⟨fun ⟨pieces, run, cover, _⟩ => ⟨pieces, run, cover⟩,
    fun ⟨pieces, run, cover⟩ => ⟨pieces, run, cover, allFit devices run⟩⟩

def proof (input : Input) (result : Result) (cursor : Cursor) (last : Store) : Prop :=
  ∃ boundary : Boundary, boundary.initial = initialCells input ∧ boundary.finalMap = last ∧
    RCSModel.AbstractPermCS.Accepts (program devices)
      (Network.statement (OpenClient.inputs boundary (entry input, terminal result cursor)) [])

theorem rcs_iff (input : Input) (result : Result) (cursor : Cursor) (last : Store) :
    proof devices input result cursor last ↔
      ∃ fuel, evaluate devices fuel input = some (result, cursor, last) := by
  unfold proof program
  simp only [Network.accepts_iff]
  exact evaluate_iff ..

/-- End-to-end statement in terms of the existing opcode bodies, with
each resource command interpreted by the scalar implementation. -/
theorem opcode_rcs_iff (input : Input) (result : Result) (cursor : Cursor) (last : Store) :
    proof devices input result cursor last ↔
      ∃ dispatches, Run (opcode devices)
        (.inl input.entry, (entry input).2, initialCells input) dispatches
        (.inr result, cursor, last) := by
  rw [rcs_iff, ← evaluate_iff]
  exact entry_iff devices input.entry (entry input).2 (initialCells input) result cursor last

theorem unique {input first second left right last other}
    (a : proof devices input first left last)
    (b : proof devices input second right other) :
    first = second ∧ left = right ∧ last = other :=
  deterministic devices ((evaluate_iff ..).mpr ((rcs_iff ..).mp a))
    ((evaluate_iff ..).mpr ((rcs_iff ..).mp b))

end ZkEvm.EVM.Scalar
