import ZkEvm.EVM.Scalar.Opcode

/-! Two witnesses can use different finite declarations. Embed both in one
store on their union. Deterministic control then fixes the complete trace,
including overwritten values and writes made by reverted children. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar Lowering

def common (left right : Boundary) : Scalar.Store :=
  fun key => if key ∈ left.keys then left.initial key else right.initial key

variable (devices : Devices)

def Trace (boundary : Boundary) (before : Control) (result : Result) (cursor : Cursor)
    (steps : List (List Access)) : Prop :=
  Run (transition devices) (before, boundary.initial) steps (terminal result cursor, boundary.finalMap) ∧
    InlineMemory.covered boundary steps.flatten

theorem relocate {boundary before result cursor steps}
    (trace : Trace devices boundary before result cursor steps)
    (other : Scalar.Store) (agree : ∀ key ∈ boundary.keys, other key = boundary.initial key) :
    ∃ last, Run (transition devices) (before, other) steps (terminal result cursor, last) := by
  obtain ⟨control, accesses⟩ := separate devices trace.1
  obtain ⟨last, replay⟩ := MemoryBus.transplant accesses other fun op member => agree _ (trace.2 op member)
  exact ⟨_, pair devices control replay⟩

private theorem lockstep {start finish left}
    (one : Run (transition devices) start left finish)
    {result cursor store} (ends : finish = (terminal result cursor, store))
    {right answer state finalMap}
    (two : Run (transition devices) start right (terminal answer state, finalMap)) :
    left = right ∧ result = answer ∧ cursor = state := by
  induction one generalizing right with
  | nil start =>
    subst start
    cases two with
    | nil => exact ⟨rfl, rfl, rfl⟩
    | cons head _ => simp [transition, terminal, execute, script, Script.run] at head
  | @cons start ops middle rest finish first _ smaller =>
    cases two with
    | nil => simp [transition, terminal, execute, script, Script.run] at first
    | @cons _ block next tail _ second later =>
      have eq := Option.some.inj (first.symm.trans second)
      simp only [Prod.mk.injEq] at eq
      have same : middle = next := Prod.ext eq.1 eq.2.1
      have blockEq : ops = block := eq.2.2
      subst next block
      obtain ⟨rfl, resultEq, stateEq⟩ := smaller ends later
      exact ⟨rfl, resultEq, stateEq⟩

theorem replay {left right before result answer cursor state steps other}
    (one : Trace devices left before result cursor steps)
    (two : Trace devices right before answer state other)
    (agree : ∀ key ∈ left.keys, key ∈ right.keys → left.initial key = right.initial key) :
    steps = other ∧ result = answer ∧ cursor = state := by
  obtain ⟨_, first⟩ := relocate devices one (common left right) (by
    intro key mem; simp [common, mem])
  obtain ⟨_, second⟩ := relocate devices two (common left right) (by
    intro key mem; unfold common; split
    · exact agree key (by assumption) mem
    · rfl)
  exact lockstep devices first rfl second

end ZkEvm.EVM.Roots
