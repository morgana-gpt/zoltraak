import ZkEvm.EVM.Lowering.Routing

set_option autoImplicit false
namespace ZkEvm.EVM.Fault
open Ports

def project : Next → Registers → Output
  | .inl next, registers => .inl ⟨next, registers⟩
  | .inr result, _ => .inr result

/-- Recovery on an exception uses the original registers. An ordinary
completion keeps every effect, including a fetch of an undefined byte.
In that case the next invocation goes directly to recovery. -/
def continuation (registers : Registers) (answer : Attempt)
    (result : Output) (tail : History) : Prop :=
  match answer with
  | .error _ => recovery.accepts registers result tail
  | .ok (next, after) => result = project next after ∧ tail = []

def invoke (crypto : Primitives) (dispatch : Dispatch) (registers : Registers)
    (result : Output) (events : History) : Prop :=
  if live : installed dispatch then
    ∃ answer before tail, events = before ++ tail ∧
      (client crypto dispatch live).accepts registers answer before ∧
      continuation registers answer result tail
  else recovery.accepts registers result events

theorem recovery_iff (registers : Registers) (result : Output) (events : History) :
    recovery.accepts registers result events ↔
      Script.Local (Opcode.Add.unwinding registers) result events := by
  rw [recovery.correct, Opcode.Add.unwind_eq]
  rfl

theorem invoke_iff (crypto : Primitives) (dispatch : Dispatch) (registers : Registers)
    (result : Output) (events : History) :
    invoke crypto dispatch registers result events ↔
      Script.Local (unitBody crypto dispatch registers) result events := by
  unfold invoke
  split
  next live =>
    unfold unitBody
    constructor
    · rintro ⟨answer, before, tail, rfl, accepted, continued⟩
      have start := ((client crypto dispatch live).correct ..).mp accepted
      rcases answer with _ | ⟨next, after⟩
      · obtain ⟨answer, left, right, rfl, ran, returned⟩ :=
          (Script.local_bind ..).mp ((recovery_iff ..).mp continued)
        rw [← List.append_assoc]
        exact (Script.local_bind ..).mpr ⟨answer, _, _, rfl, (Script.local_bind ..).mpr
          ⟨_, _, _, rfl, start, ran⟩, returned⟩
      · obtain ⟨rfl, rfl⟩ := continued
        rw [List.append_nil]
        refine (Script.local_bind ..).mpr ⟨.ok (next, after), before, [], by simp,
          (Script.local_bind ..).mpr ⟨_, before, [], by simp, start, .pure _⟩, ?_⟩
        cases next <;> exact .pure _
    · intro ran
      obtain ⟨answer, history, trailer, rfl, action, projected⟩ := (Script.local_bind ..).mp ran
      obtain ⟨attempt, before, tail, rfl, start, recoveryStep⟩ := (Script.local_bind ..).mp action
      rw [List.append_assoc]
      refine ⟨attempt, before, _, rfl, ((client crypto dispatch live).correct ..).mpr start, ?_⟩
      rcases attempt with _ | ⟨next, after⟩
      · exact (recovery_iff ..).mpr ((Script.local_bind ..).mpr
          ⟨_, _, _, rfl, recoveryStep, projected⟩)
      · cases recoveryStep
        cases next <;> cases projected <;> exact ⟨rfl, rfl⟩
  next missing =>
    rw [recovery_iff]
    unfold unitBody
    rw [absent crypto dispatch (Bool.eq_false_iff.mpr missing)]
    rfl

def step (crypto : Primitives) : Step Point Dispatch := fun before dispatch after =>
  ∃ registers, before.1 = .inl ⟨dispatch, registers⟩ ∧
    ∃ history, invoke crypto dispatch registers after.1 history ∧
      Run (Script.step (Lowering.Driver.handler (handle crypto))) before.2 history after.2

theorem step_eq (crypto : Primitives) :
    step crypto = splitStep (Private := fun _ => Empty) (witness crypto) := by
  funext before dispatch after
  apply propext
  unfold step splitStep
  refine exists_congr fun registers => and_congr_right fun _ => exists_congr fun history =>
    and_congr_left fun _ => ?_
  rw [invoke_iff, (witness crypto dispatch).correct]
  constructor
  · intro ran; exact ⟨_, ran, .refl _⟩
  · rintro ⟨trace, ran, perm⟩
    obtain ⟨rfl, _⟩ := Bus.packet_unique perm
    exact ran

theorem accepts_iff (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) :
    Accepts crypto input result finalState ↔
      ∃ units, Run (step crypto) (.inl input.entry, input.store) units (.inr result, finalState) := by
  rw [step_eq]
  exact Ports.accepts_iff ..

end ZkEvm.EVM.Fault
