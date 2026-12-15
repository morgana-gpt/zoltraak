import ZkEvm.EVM.Scalar.Input
import ZkEvm.EVM.Lowering.Table

/-! Independent opcode semantics. Each command runs to completion before
the opcode receives its reply. There are no tickets, reply buffers or
visit widths in this definition. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Ports

abbrev Resource := Cursor × Store

def action (code : M Progress) (before : Resource) (progress : Progress) (after : Resource) : Prop :=
  ∃ events, Script.run handler before.2 (code before.1) = some ((progress, after.1), after.2, events)

variable (devices : Devices)

inductive Finish : M Progress → Resource → Atom → Resource → Prop
  | done {code before value after} :
      action code before (.done value) after → Finish code before value after
  | more {code before job middle value after} :
      action code before (.more job) middle → Finish (tick devices job) middle value after →
      Finish code before value after

def select (command : Command) : Option Job → M Progress
  | none => start devices command
  | some job => tick devices job

inductive UnitRun : Option Job → BodyCode → Resource → Output → Resource → Nat → Prop
  | pure (out state) : UnitRun none (.pure out) state out state 0
  | ask {command next job before atom reply middle out after width} :
      Finish devices (select devices command job) before atom middle →
      answer command atom = some reply →
      UnitRun none (next reply) middle out after width →
      UnitRun job (.ask command next) before out after (width + 1)

def body (hot : Hot) := unitBody devices.crypto hot.dispatch hot.registers

def opcode : Step (Output × Resource) Dispatch := fun before dispatch after =>
  ∃ registers width, before.1 = .inl ⟨dispatch, registers⟩ ∧
    UnitRun devices none (unitBody devices.crypto dispatch registers)
      before.2 after.1 after.2 width

theorem conforms {job code before out after width}
    (unit : UnitRun devices job code before out after width) :
    ∃ history : History, Script.Local code out history ∧ history.length = width := by
  induction unit with
  | pure => exact ⟨[], .pure _, rfl⟩
  | @ask command next job before atom reply middle out after width _ _ _ shorter =>
    obtain ⟨history, checked, rfl⟩ := shorter
    exact ⟨⟨command, reply⟩ :: history, .ask checked, rfl⟩

theorem unitBound {hot before out after width}
    (unit : UnitRun devices none (body devices hot) before out after width) : width ≤ 19 := by
  obtain ⟨history, checked, rfl⟩ := conforms devices unit
  have bound := profile_limit hot.dispatch
  simp only [List.all_eq_true, decide_eq_true_eq] at bound
  exact bound _ (unit_width (dispatch_ports devices.crypto hot.dispatch) checked)

def point (phase : Phase) (resource : Resource) : Control × Store :=
  ((phase, resource.1), resource.2)

def project : Output → Phase
  | .inl hot => .busy {hot}
  | .inr result => .halted result

def remaining (work : Work) := resume work.replies (body devices work.hot)

theorem append_reply (replies : List Atom) (code : BodyCode) (atom : Atom) :
    resume (replies ++ [atom]) code = resume [atom] (resume replies code) := by
  induction replies generalizing code with
  | nil => rfl
  | cons value rest shorter =>
    cases code with
    | pure | reject => rfl
    | ask command next =>
      simp only [List.cons_append, resume]
      cases answer command value with
      | none => rfl
      | some reply => exact shorter (next reply)

private theorem run_map {A B : Type} (f : A → B) (code : Code A) (store : Store) :
    Script.run handler store (code >>= fun a => pure (f a)) =
    (Script.run handler store code).map (fun (a, last, events) => (f a, last, events)) := by
  induction code generalizing store with
  | pure | reject => rfl
  | ask query next smaller =>
    change Script.run handler store (.ask query (fun reply => next reply >>= fun a => pure (f a))) = _
    simp only [Script.run]
    cases handler query store with
    | none => rfl
    | some pair =>
      obtain ⟨reply, updated⟩ := pair
      have reduce {X Y : Type} (x : X) (k : X → Option Y) : (some x >>= k) = k x := rfl
      simp only [reduce]
      rw [smaller]
      cases Script.run handler updated (next reply) <;> rfl

def moves (before after : Control × Store) : Prop := ∃ ops, transition devices before ops after

private theorem mapped (work : Work) (code : M Progress) (before : Resource)
    (after : Control × Store) :
    (∃ events, Script.run handler before.2
      ((do return advance work (← code) : M Phase) before.1) =
      some (after.1, after.2, events)) ↔
    ∃ progress updated, action code before progress updated ∧
      after = point (advance work progress) updated := by
  have same : Script.run handler before.2 ((do return advance work (← code) : M Phase) before.1) =
      (Script.run handler before.2 (code before.1)).map
        (fun (pair, last, events) => ((advance work pair.1, pair.2), last, events)) :=
    run_map (fun (pair : Progress × Cursor) => (advance work pair.1, pair.2)) (code before.1) before.2
  rw [same]
  unfold action
  cases ran : Script.run handler before.2 (code before.1) with
  | none => simp
  | some triple =>
    rcases triple with ⟨⟨progress, cursor⟩, last, events⟩
    constructor
    · rintro ⟨_, equal⟩
      obtain ⟨first, second, _⟩ := by simpa using equal
      exact ⟨progress, (cursor, last), ⟨events, rfl⟩, Prod.ext first.symm second.symm⟩
    · rintro ⟨_, _, ⟨_, eq⟩, rfl⟩
      cases eq
      exact ⟨_, rfl⟩


theorem moves_busy (work : Work) (before : Resource) (after : Control × Store) :
    moves devices (point (.busy work) before) after ↔ work.replies.length ≤ 19 ∧
      ∃ events, Script.run handler before.2 (perform devices work before.1) =
        some (after.1, after.2, events) := by
  unfold moves transition point execute
  dsimp only [script]
  split
  · rename_i short
    simp only [short, true_and]
    cases Script.run handler before.2 (perform devices work before.1) with
    | none => simp
    | some triple => rcases triple with ⟨next, last, events⟩; simp
  · rename_i long
    simp [long, Script.run]

theorem moves_ask {work : Work} {command : Command} {next}
    (waiting : remaining devices work = .ask command next) (before : Resource)
    (after : Control × Store) :
    moves devices (point (.busy work) before) after ↔ work.replies.length ≤ 19 ∧
    ∃ progress updated, action (select devices command work.job) before progress updated ∧
      after = point (advance work progress) updated := by
  rw [moves_busy, ← mapped]
  unfold remaining body at waiting
  unfold perform
  cases work.job <;> simp only [waiting, select]

theorem moves_pure {work : Work} {out}
    (idle : work.job = none) (done : remaining devices work = .pure out)
    (before : Resource) (after : Control × Store) :
    moves devices (point (.busy work) before) after ↔ work.replies.length ≤ 19 ∧
      after = point (project out) before := by
  rw [moves_busy]
  unfold remaining body at done
  unfold perform
  simp only [idle, done]
  cases out <;> rcases after with ⟨ctrl, store⟩ <;>
    change (_ ∧ ∃ events, some (_, before.2, []) = some (ctrl, store, events)) ↔ _ <;>
    simp [point, project, eq_comm]

theorem no_reject {work : Work} (idle : work.job = none)
    (rejected : remaining devices work = .reject) (before : Resource) (after : Control × Store) :
    ¬moves devices (point (.busy work) before) after := by
  rw [moves_busy]
  unfold remaining body at rejected
  simp [perform, idle, rejected, reject, Script.run]

theorem next_reply {work : Work} {command : Command} {next} {atom : Atom}
    (waiting : remaining devices work = .ask command next) :
    remaining devices {work with replies := work.replies ++ [atom], job := none} =
      match answer command atom with | some value => next value | none => .reject := by
  unfold remaining at *
  rw [append_reply, waiting]
  cases eq : answer command atom <;> simp [resume, eq]

end ZkEvm.EVM.Scalar
