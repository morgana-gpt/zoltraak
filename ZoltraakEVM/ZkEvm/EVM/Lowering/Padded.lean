import ZkEvm.EVM.Lowering.OneShot

/-! Fixed output arity with inactive slots on the exceptional path. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fault
open Ports

abbrev Slot := Option (Lowering.Packet Reply Unit)
abbrev Claim (Answer : Type) := Registers × Answer

def packets (history : History) := Bus.canonical history ((), ())
def slots (capacity : Nat) (history : History) : List Slot :=
  (packets history).map some ++ List.replicate (capacity - history.length) none

theorem active (capacity : Nat) (history : History) :
    (slots capacity history).filterMap id = packets history := by
  have empty (count : Nat) : (List.replicate count (none : Slot)).filterMap id = [] := by
    induction count <;> simp_all [List.replicate_succ]
  simp [slots, empty, List.filterMap_map, Function.comp_def]

structure Plan (Answer : Type) where
  code : Registers → ScriptBody Answer
  slow : Answer → Bool
  optimistic : List Nat
  capacity : Nat
  covers : ∀ registers answer history, Script.Local (code registers) answer history →
    if slow answer then history.length ≤ capacity else history.length ∈ optimistic

namespace Plan
variable {Answer : Type} (plan : Plan Answer)
abbrev Tag := Fin (plan.optimistic.length + 1)
abbrev Candidate := plan.Tag × Claim Answer × History

def width : plan.Tag → Nat := Fin.cases plan.capacity plan.optimistic.get

def allowed (tag : plan.Tag) (answer : Answer) (length : Nat) : Prop :=
  if plan.slow answer then tag = 0 ∧ length ≤ plan.capacity
  else tag ≠ 0 ∧ length = plan.width tag

def family : Lowering.Family (Claim Answer) Slot plan.Candidate (plan.optimistic.length + 1) where
  input candidate := candidate.2.1
  outputs candidate := slots (plan.width candidate.1) candidate.2.2
  width tag := plan.width tag + 1
  check tag candidate := tag = candidate.1 ∧
    plan.allowed tag candidate.2.1.2 candidate.2.2.length ∧
    row candidate.2.2.length (plan.code candidate.2.1.1) candidate.2.1.2 candidate.2.2

theorem select {registers : Registers} {answer : Answer} {history : History}
    (ran : Script.Local (plan.code registers) answer history) :
    ∃ tag, plan.allowed tag answer history.length := by
  have bound := plan.covers _ _ _ ran
  unfold allowed
  split at bound
  next slow => exact ⟨0, by rw [ite_eq_left slow]; exact ⟨rfl, bound⟩⟩
  next fast =>
    obtain ⟨index, equal⟩ := List.mem_iff_get.mp bound
    exact ⟨index.succ, by rw [ite_eq_right fast]; exact ⟨Fin.succ_ne_zero _, by simpa [width] using equal.symm⟩⟩

theorem optimistic_slots {tag : plan.Tag} {answer : Answer} {history : History}
    (enabled : plan.allowed tag answer history.length) (fast : tag ≠ 0) :
    slots (plan.width tag) history = (packets history).map some := by
  unfold allowed at enabled
  split at enabled
  · exact False.elim (fast enabled.1)
  · simp [slots, enabled.2]

def accepts (registers : Registers) (answer : Answer) (history : History) : Prop :=
  ∃ outputs, plan.family.table.accepts [(registers, answer)] outputs ∧
    (outputs.filterMap id).Perm (packets history)

theorem correct (registers : Registers) (answer : Answer) (history : History) :
    plan.accepts registers answer history ↔ Script.Local (plan.code registers) answer history := by
  constructor
  · rintro ⟨outputs, accepted, order⟩
    obtain ⟨tag, ⟨chosen, claim, trace⟩, ⟨⟨_, _, checked⟩, _⟩, input, perm⟩ :=
      (plan.family.single ..).mp accepted
    change claim = (registers, answer) at input
    subst claim
    have same := (perm.symm.filterMap id).trans order
    change ((slots (plan.width chosen) trace).filterMap id).Perm _ at same
    rw [active] at same
    obtain ⟨rfl, _⟩ := Bus.packet_unique same
    exact row_sound checked
  · intro ran
    obtain ⟨tag, enabled⟩ := plan.select ran
    have enough : history.length ≤ plan.width tag := by
      unfold allowed at enabled
      split at enabled
      · obtain ⟨rfl, bound⟩ := enabled
        exact bound
      · exact Nat.le_of_eq enabled.2
    refine ⟨slots (plan.width tag) history, (plan.family.single ..).mpr
      ⟨tag, (tag, (registers, answer), history), ⟨⟨rfl, enabled, row_complete ran⟩, ?_⟩, rfl, .refl _⟩,
      by rw [active]⟩
    change (slots (plan.width tag) history).length = plan.width tag + 1
    simp [slots, packets, Bus.canonical]
    omega

end Plan
end ZkEvm.EVM.Fault
