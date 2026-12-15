import ZkEvm.EVM.Fixed.Link

/-! Recover opcode semantics after the reversible entry transition.
This statement mentions no ports, tickets or suspended reply buffers. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar

def MessageRun (pre : Precompiles) (msg : Message) (start : Scalar.Store)
    (result : Result) (cursor : Cursor) (last : Scalar.Store) : Prop :=
  ∃ hot active live events dispatches,
    Script.run handler start (prepare msg (root msg).2) = some ((hot, active), live, events) ∧
    Run (opcode pre.devices) (.inl hot, active, live) dispatches (.inr result, cursor, last)

private theorem admission {pre : Precompiles} {msg start ops next live} :
    transition pre.devices (root msg, start) ops (next, live) ↔
      ∃ hot active events,
        Script.run handler start (prepare msg (root msg).2) = some ((hot, active), live, events) ∧
        next = initial hot active ∧ ops = events.map operation := by
  let code := prepare msg (root msg).2
  let enter := fun pair : Hot × Cursor => (Script.Code.pure (Answer := Response)
    (initial pair.1 pair.2))
  change execute pre.devices (root msg) start = some (next, live, ops) ↔ _
  rw [execute_iff]
  constructor
  · rintro ⟨⟨events, checked, rfl⟩, memory⟩
    obtain ⟨⟨hot, active⟩, before, after, rfl, prepared, ready⟩ :=
      (Script.local_bind code enter next events).mp checked
    cases ready
    rw [List.append_nil] at memory ⊢
    exact ⟨hot, active, before,
      (Script.coupled ..).mpr ⟨prepared, (trace_iff ..).mpr memory⟩, rfl, rfl⟩
  · rintro ⟨hot, active, events, ran, rfl, rfl⟩
    obtain ⟨prepared, memory⟩ := (Script.coupled ..).mp ran
    exact ⟨⟨events, (Script.local_bind code enter _ _).mpr
      ⟨(hot, active), events, [], (List.append_nil _).symm, prepared, .pure _⟩, rfl⟩,
      (trace_iff ..).mp memory⟩

theorem message_iff (pre : Precompiles) (msg : Message) (start : Scalar.Store)
    (result : Result) (cursor : Cursor) (last : Scalar.Store) :
    Scalar.Path pre.devices (root msg, start) (terminal result cursor, last) ↔
      MessageRun pre msg start result cursor last := by
  constructor
  · rintro ⟨_, ran⟩
    cases ran with
    | @cons _ ops next rest _ head tail =>
      rcases next with ⟨phase, live⟩
      obtain ⟨hot, active, events, prepared, rfl, _⟩ := (admission (pre := pre)).mp head
      obtain ⟨dispatches, opcodes⟩ := (opcode_iff pre.devices hot (active, live)
        result (cursor, last)).mp ⟨rest, tail⟩
      exact ⟨hot, active, live, events, dispatches, prepared, opcodes⟩
  · rintro ⟨hot, active, live, events, dispatches, prepared, opcodes⟩
    obtain ⟨pieces, ran⟩ := (opcode_iff pre.devices hot (active, live)
      result (cursor, last)).mpr ⟨dispatches, opcodes⟩
    exact ⟨events.map operation :: pieces, .cons (t := (initial hot active, live))
      ((admission (pre := pre)).mpr ⟨hot, active, events, prepared, rfl, rfl⟩) ran⟩

theorem Execution.opcodes {pre stmt data witness} (accepted : Execution pre stmt data witness) :
    MessageRun pre stmt.input.message (boundary witness.rows accepted.sorted).initial
      stmt.claim.result witness.cursor (boundary witness.rows accepted.sorted).finalMap :=
  (message_iff ..).mp ⟨_, accepted.trace.1⟩

end ZkEvm.EVM.Fixed
