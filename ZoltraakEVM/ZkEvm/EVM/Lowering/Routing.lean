import ZkEvm.EVM.Lowering.Padded
import ZkEvm.EVM.Lowering.Table
import ZkEvm.EVM.Lowering.Add

set_option autoImplicit false
namespace ZkEvm.EVM.Fault
open Ports

abbrev Attempt := Except Unit (Next × Registers)

def installed (dispatch : Dispatch) : Bool := !(profile dispatch).done.isEmpty

set_option maxHeartbeats 1000000 in
theorem absent (crypto : Primitives) (dispatch : Dispatch) (missing : installed dispatch = false) :
    dispatchBody crypto dispatch = throw () := by
  cases dispatch with
  | entry | native => contradiction
  | opcode byte =>
    change (!(opcodeProfile byte.toNat).done.isEmpty) = false at missing
    change opcodeBody crypto byte.toNat = _
    generalize byte.toNat = opcode at *
    unfold opcodeBody
    split
    all_goals try (exfalso; revert missing; decide)
    simp only [opcodeProfile, *] at missing
    split
    · simp_all only [ite_eq_left, arithmeticProfile]
      split at missing <;> try contradiction
      split at missing <;> contradiction
    split
    · simp_all only [ite_eq_left, environmentProfile]
      repeat' first | contradiction | split at missing
    split
    · simp_all only [ite_eq_left, stackProfile]
      repeat' first | contradiction | split at missing
    split
    · simp_all only [ite_eq_left]; contradiction
    · rfl

def needsRecovery : Attempt → Bool
  | .error _ => true
  | .ok (.inl next, _) => !installed next
  | .ok (.inr _, _) => false

def capacity (widths : List Nat) : Nat := widths.foldr max 0

private theorem within {widths : List Nat} {n : Nat} (member : n ∈ widths) :
    n ≤ capacity widths := by
  induction widths with
  | nil => contradiction
  | cons first rest smaller =>
    rcases List.mem_cons.mp member with rfl | tail
    · exact Nat.le_max_left ..
    · exact Nat.le_trans (smaller tail) (Nat.le_max_right ..)

/-- Only installed dispatches have a client. Tag zero handles an exception
or an ordinary completion whose next byte is absent. -/
def client (crypto : Primitives) (dispatch : Dispatch) (_live : installed dispatch) : Plan Attempt where
  code registers := ((dispatchBody crypto dispatch).run registers).run
  slow := needsRecovery
  optimistic := (profile dispatch).done
  capacity := capacity ((profile dispatch).done ++ (profile dispatch).failed)
  covers := by
    intro registers answer history ran
    have member := dispatch_ports crypto dispatch registers answer history ran
    cases answer with
    | error => exact within (List.mem_append_right _ member)
    | ok =>
      split
      · exact within (List.mem_append_left _ member)
      · exact member

/-- The same four-slot component serves root faults and suspended callers. -/
def recovery : Plan Output where
  code _ := Opcode.fault
  slow _ := true
  optimistic := []
  capacity := 4
  covers := by
    intro registers answer history ran
    cases (Opcode.Add.exit_iff ..).mp ran <;> simp

def count (dispatch : Dispatch) :=
  if installed dispatch then (profile dispatch).done.length + 1 else 0

end ZkEvm.EVM.Fault
