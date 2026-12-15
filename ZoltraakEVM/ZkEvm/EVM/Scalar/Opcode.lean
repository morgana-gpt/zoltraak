import ZkEvm.EVM.Scalar.Semantics
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Ports

variable (devices : Devices)

def Path (before after : Control × Store) : Prop :=
  ∃ pieces, Run (transition devices) before pieces after

theorem join {before middle after} (a : Path devices before middle) (b : Path devices middle after) :
    Path devices before after := by
  obtain ⟨_, first⟩ := a
  obtain ⟨_, last⟩ := b
  exact ⟨_, first.append last⟩

theorem single {before after} (one : moves devices before after) : Path devices before after := by
  obtain ⟨ops, first⟩ := one
  exact ⟨[ops], .cons first (.nil _)⟩

theorem finish_path {code before value after} (completed : Finish devices code before value after)
    {work : Work} {command next} (waiting : remaining devices work = .ask command next)
    (selected : code = select devices command work.job) (short : work.replies.length ≤ 19) :
    Path devices (point (.busy work) before) (point (advance work (.done value)) after) := by
  induction completed generalizing work with
  | done ran =>
    rw [selected] at ran
    exact single devices ((moves_ask devices waiting ..).mpr ⟨short, _, _, ran, rfl⟩)
  | @more code before job middle value after ran _ shorter =>
    rw [selected] at ran
    have first := single devices ((moves_ask devices waiting before
      (point (.busy {work with job := some job}) middle)).mpr ⟨short, _, _, ran, rfl⟩)
    exact join devices first (shorter (work := {work with job := some job}) waiting rfl short)

theorem unit_path {job code before out after width}
    (unit : UnitRun devices job code before out after width)
    {work : Work} (current : remaining devices work = code) (same : work.job = job)
    (short : work.replies.length + width ≤ 19) :
    Path devices (point (.busy work) before) (point (project out) after) := by
  induction unit generalizing work with
  | pure =>
    exact single devices ((moves_pure devices same current ..).mpr ⟨by omega, rfl⟩)
  | @ask command next job before atom reply middle out after width completed answerEq _ shorter =>
    have first := finish_path devices completed current (by rw [same]) (by omega)
    apply join devices first
    let advanced : Work := {work with replies := work.replies ++ [atom], job := none}
    apply shorter (work := advanced) _ rfl
    · simp only [advanced, List.length_append, List.length_cons, List.length_nil]; omega
    · rw [show remaining devices advanced = _ from next_reply (atom := atom) devices current, answerEq]

theorem lower {before after units} (execution : Run (opcode devices) before units after) :
    Path devices (point (project before.1) before.2) (point (project after.1) after.2) := by
  induction execution with
  | nil => exact ⟨[], .nil _⟩
  | @cons before dispatch middle rest after first _ shorter =>
    obtain ⟨registers, width, hot, unit⟩ := first
    rw [hot]
    let active : Hot := ⟨dispatch, registers⟩
    exact join devices (unit_path devices unit (work := {hot := active}) rfl rfl
      (by simpa using unitBound devices (hot := active) unit)) shorter


private theorem recover (result : Result) (last : Resource) (fuel : Nat)
    (work : Work) (before : Resource) (pieces : List (List Access))
    (short : pieces.length < fuel)
    (valid : work.job = none ∨ ∃ command next, remaining devices work = .ask command next)
    (chain : Run (transition devices) (point (.busy work) before) pieces
      (point (.halted result) last)) :
    ∃ out middle width, UnitRun devices work.job (remaining devices work) before out middle width ∧
      ∃ units, Run (opcode devices) (out, middle) units (.inr result, last) := by
  induction fuel generalizing work before pieces with
  | zero => omega
  | succ fuel smaller =>
    cases chain with
    | @cons _ ops state rest _ head tail =>
      rw [List.length_cons] at short
      have move : moves devices (point (.busy work) before) state := ⟨ops, head⟩
      cases eq : remaining devices work with
      | reject =>
        have idle : work.job = none := valid.resolve_right (by simp [eq])
        exact (no_reject devices idle eq before state move).elim
      | pure out =>
        have idle : work.job = none := valid.resolve_right (by simp [eq])
        obtain ⟨_, rfl⟩ := (moves_pure devices idle eq before state).mp move
        rw [idle]
        refine ⟨out, before, 0, .pure _ _, ?_⟩
        cases out with
        | inl hot =>
          obtain ⟨next, middle, width, unit, units, ran⟩ :=
            smaller {hot} before rest (by omega) (.inl rfl) tail
          exact ⟨hot.dispatch :: units, .cons (t := (next, middle)) ⟨hot.registers, width, rfl, unit⟩ ran⟩
        | inr answer =>
          cases before; cases last
          cases tail with
          | nil => exact ⟨[], .nil _⟩
          | cons impossible _ => simp [transition, point, project, execute, script, Script.run] at impossible
      | ask command next =>
        obtain ⟨_, progress, updated, performed, rfl⟩ := (moves_ask devices eq before state).mp move
        cases progress with
        | more job =>
          obtain ⟨out, middle, width, unit, rest⟩ :=
            smaller {work with job := some job} updated rest (by omega)
              (.inr ⟨command, next, eq⟩) tail
          change UnitRun devices (some job) (remaining devices work) _ _ _ _ at unit
          rw [eq] at unit
          cases unit with
          | ask completed matched remainingRun =>
            exact ⟨_, _, _, .ask (.more performed completed) matched remainingRun, rest⟩
        | done value =>
          let advanced : Work := {work with replies := work.replies ++ [value], job := none}
          obtain ⟨out, middle, width, unit, rest⟩ :=
            smaller advanced updated rest (by omega) (.inl rfl) tail
          rw [show remaining devices advanced = _ from next_reply (atom := value) devices eq] at unit
          cases matched : answer command value with
          | none => rw [matched] at unit; cases unit
          | some reply =>
            rw [matched] at unit
            exact ⟨_, _, _, .ask (.done performed) matched unit, rest⟩

theorem opcode_iff (hot : Hot) (before : Resource) (result : Result) (last : Resource) :
    Path devices (point (.busy {hot}) before) (point (.halted result) last) ↔
      ∃ units, Run (opcode devices) (.inl hot, before) units (.inr result, last) := by
  constructor
  · rintro ⟨pieces, chain⟩
    obtain ⟨out, middle, width, unit, units, ran⟩ := recover devices result last _
      {hot} before pieces (Nat.lt_succ_self _) (.inl rfl) chain
    exact ⟨hot.dispatch :: units, .cons (t := (out, middle)) ⟨hot.registers, width, rfl, unit⟩ ran⟩
  · rintro ⟨_, run⟩
    exact lower devices run

theorem entry_iff (hot : Hot) (cursor : Cursor) (store : Store) (result : Result)
    (finalCursor : Cursor) (last : Store) :
    accepts devices (initial hot cursor) store result finalCursor last ↔
      ∃ units, Run (opcode devices) (.inl hot, cursor, store) units (.inr result, finalCursor, last) := by
  rw [accepts_iff, ← opcode_iff]
  constructor
  · rintro ⟨fuel, ran⟩
    obtain ⟨pieces, _, chain⟩ := (run_iff ..).mp ran
    exact ⟨pieces, chain⟩
  · rintro ⟨pieces, chain⟩
    exact ⟨pieces.length, (run_iff ..).mpr ⟨pieces, Nat.le_refl _, chain⟩⟩

end ZkEvm.EVM.Scalar
