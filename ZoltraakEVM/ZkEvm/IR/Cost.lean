import ZkEvm.IR.Program
import ZkEvm.ResourceCost

/-! Count data-cell accesses, excluding height checks, shape constraints,
boundary tokens and the encoding width of the payload. -/
set_option autoImplicit false
namespace ZkEvm.IR

variable {Value Key : Type}

namespace Stack

def price : Op Value → Nat
  | .replace removed inserted => removed.length + inserted.length
  | .peek .. => 1
  | .height _ | .reset => 0

theorem cost {initialHeight finalHeight accesses} {operations : List (Op Value)}
    (trace : History.Emits emit initialHeight operations accesses finalHeight) :
    accesses.length = (operations.map price).sum := by
  have reads (height : Nat) (removed : List Value) : (pops height removed).length = removed.length := by
    induction removed generalizing height with
    | nil => rfl
    | cons _ _ inductionHypothesis => simp [pops, inductionHypothesis]
  have writes (height : Nat) (inserted : List Value) : (pushes height inserted).length = inserted.length := by
    induction inserted with
    | nil => rfl
    | cons _ _ inductionHypothesis => simp [pushes, inductionHypothesis]
  refine History.exact_cost _ ?_ trace
  intro height operation accesses nextHeight emission
  cases operation <;> simp only [emit] at emission <;> rcases emission with ⟨_, emission⟩
  all_goals simp_all [price]

end Stack

namespace Log

def Batch.cost (batch : Batch Key Value) :=
  batch.map.length + (batch.undo.map Stack.price).sum + (batch.cuts.map Stack.price).sum

def price : Cmd Key Value → Nat
  | .act (.read ..) => 1
  | .act (.write ..) | .act (.exchange ..) => 4
  | .save | .release | .restore => 1

private theorem pays {command : Cmd Key Value} {batch before after}
    (issue : Issue command batch) (replay : Replay before batch after) :
    batch.cost + 2 * after.undo.length ≤ price command + 2 * before.undo.length := by
  have undoRun := replay.1
  cases issue with
  | release mark outerDepth =>
    cases outerDepth <;> simp [head, empty, Stack.step] at undoRun <;>
      simp [Batch.cost, price, Stack.price, undoRun]
  | restore mark records =>
    simp [head, empty, Stack.step] at undoRun
    simp [Batch.cost, price, Stack.price, undoRun.1]
    omega
  | _ =>
    simp [head, empty, Stack.step] at undoRun
    simp [Batch.cost, price, Stack.price]
    all_goals
      first | rw [undoRun] | rw [undoRun.2] | rw [undoRun.1]
      try simp only [List.length_cons]
      omega

/-- Each logged write pays for one map exchange and one private push,
and reserves two more accesses for a possible inverse write and pop. -/
theorem cost {commands : List (Cmd Key Value)} {batch before after}
    (low : Lower commands batch) (replay : Replay before batch after) :
    batch.cost + 2 * after.undo.length ≤ (commands.map price).sum + 2 * before.undo.length := by
  induction low generalizing before with
  | nil =>
    have undoTail := empty.mp replay.1
    simp [Batch.cost, undoTail]
  | @cons command commands batch remainingBatch first rest inductionHypothesis =>
    obtain ⟨undoRecords, undoStep, undoTail⟩ := Run.splitAt batch.undo remainingBatch.undo replay.1
    obtain ⟨markers, markerStep, markerTail⟩ := Run.splitAt batch.cuts remainingBatch.cuts replay.2
    have headCost := pays (before := before) (after := ⟨undoRecords, markers⟩) first ⟨undoStep, markerStep⟩
    have tailCost := inductionHypothesis (before := ⟨undoRecords, markers⟩) ⟨undoTail, markerTail⟩
    simp only [Batch.cost, List.length_append, List.map_append, List.sum_append,
      List.map_cons, List.sum_cons] at *
    omega

end Log
end ZkEvm.IR
