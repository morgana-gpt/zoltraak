import ZkEvm.EVM
import ZkEvm.Lowering.Choice

set_option autoImplicit false
namespace ZkEvm.EVM.Opcode
abbrev Output := Hot ⊕ Result
abbrev History := List (Sigma Reply)

def dispatch (registers : Registers) : ScriptBody Output :=
  .ask (.fetch registers.pc) fun opcode =>
    .pure (.inl ⟨.opcode opcode, {registers with pc := registers.pc + 1}⟩)

def fault : ScriptBody Output :=
  .ask .parent fun parent =>
    .ask (.leave false .empty) fun _ =>
      match parent with
      | .root _ => .pure (.inr ⟨.fault, 0, 0⟩)
      | .suspended continuation =>
        .ask (.push 0) fun (ok : Bool) =>
          if ok = true then dispatch continuation.registers else .reject

namespace Add

def circuit (registers : Registers) : ScriptBody Output :=
  .ask .pop fun first =>
    match first with
    | none => fault
    | some left => .ask .pop fun second =>
      match second with
      | none => fault
      | some right =>
        if registers.gas < 3 then fault else
        .ask (.push (left + right)) fun (ok : Bool) =>
          if ok = true then dispatch {registers with gas := registers.gas - 3} else fault

private theorem ask_congr {command : Command} {first second : Reply command → ScriptBody Output}
    (same : ∀ answer, first answer = second answer) :
    Script.Code.ask command first = .ask command second := congrArg _ (funext same)

private def unwinding (registers : Registers) : ScriptBody Output := do
  match ← ((finish .fault).run registers).run with
  | .ok (.inl next, after) => return .inl ⟨next, after⟩
  | .ok (.inr result, _) => return .inr result
  | .error _ => .reject

private theorem unwind_eq (registers : Registers) : unwinding registers = fault := by
  apply ask_congr
  intro parent
  cases parent with
  | root creating => rfl
  | suspended continuation =>
    rcases continuation with ⟨saved, resumeAt⟩
    cases resumeAt <;> apply ask_congr <;> intro answer <;> apply ask_congr <;> intro ok <;> cases ok <;> rfl

private def checked (body : Body Next) (registers : Registers) : ScriptBody Output := do
  let action : Body Next := try body catch _ => finish .fault
  match ← (action.run registers).run with
  | .ok (.inl next, after) => return .inl ⟨next, after⟩
  | .ok (.inr result, _) => return .inr result
  | .error _ => .reject

theorem circuit_eq (crypto : Primitives) (registers : Registers) :
    unitBody crypto (.opcode 1) registers = circuit registers := by
  unfold circuit
  apply ask_congr
  intro first
  cases first with
  | none => exact unwind_eq registers
  | some left =>
    apply ask_congr
    intro second
    cases second with
    | none => exact unwind_eq registers
    | some right =>
      change checked (do charge 3; push (left + right); fetch) registers =
        if registers.gas < 3 then fault else
          .ask (.push (left + right)) fun (ok : Bool) =>
            if ok then dispatch {registers with gas := registers.gas - 3} else fault
      let after := {registers with gas := registers.gas - 3}
      change checked (do
        (if registers.gas < 3 then (do throw (); set after) else set after : Body Unit)
        push (left + right)
        fetch) registers = _
      split
      · exact unwind_eq registers
      · apply ask_congr
        intro ok
        cases ok
        · exact unwind_eq registers
        · rfl

def dispatched (registers : Registers) (byte : UInt8) : Output :=
  .inl ⟨.opcode byte, {registers with pc := registers.pc + 1}⟩

inductive Exit : Output → History → Prop where
  | root (creating : Bool) : Exit (.inr ⟨.fault, 0, 0⟩)
      [⟨.parent, .root creating⟩, ⟨.leave false .empty, ()⟩]
  | parent (caller : Continuation) (byte : UInt8) : Exit (dispatched caller.registers byte)
      [⟨.parent, .suspended caller⟩, ⟨.leave false .empty, ()⟩,
       ⟨.push 0, true⟩, ⟨.fetch caller.registers.pc, byte⟩]

private theorem exit_iff (result : Output) (history : History) :
    Script.Local fault result history ↔ Exit result history := by
  constructor
  · intro run
    cases run with
    | @ask _ _ parent _ _ leave =>
      cases leave with
      | @ask _ _ answer _ _ rest =>
        cases answer
        cases parent with
        | root => cases rest; exact .root _
        | suspended caller =>
          cases rest with
          | @ask _ _ ok _ _ tail =>
            cases ok with
            | false => cases tail
            | true =>
              cases tail with
              | ask done => cases done; exact .parent _ _
  · intro exit
    cases exit with
    | root creating => exact .ask (.ask (.pure _))
    | parent caller byte => exact .ask (.ask (.ask (.ask (.pure _))))

/-- The failed push must be represented locally even though two successful
pops make it impossible with an honest stack handler. -/
inductive Failure (registers : Registers) : History → Prop where
  | first : Failure registers [⟨.pop, none⟩]
  | second (left : Word) : Failure registers [⟨.pop, some left⟩, ⟨.pop, none⟩]
  | gas (left right : Word) (short : registers.gas < 3) :
      Failure registers [⟨.pop, some left⟩, ⟨.pop, some right⟩]
  | push (left right : Word) (enough : 3 ≤ registers.gas) :
      Failure registers [⟨.pop, some left⟩, ⟨.pop, some right⟩, ⟨.push (left + right), false⟩]

def arity (tag : Fin 6) : Nat := if tag.val == 0 then 4 else tag.val + 2

/-- Tag zero only checks successful ADD. Faults share a tag by port count. -/
inductive Row (registers : Registers) : Fin 6 → Output → History → Prop where
  | success (left right : Word) (byte : UInt8) (enough : 3 ≤ registers.gas) :
      Row registers 0 (dispatched {registers with gas := registers.gas - 3} byte)
        [⟨.pop, some left⟩, ⟨.pop, some right⟩, ⟨.push (left + right), true⟩,
         ⟨.fetch registers.pc, byte⟩]
  | failed {tag : Fin 6} {result : Output} {attempt exit : History}
      (cause : Failure registers attempt) (unwind : Exit result exit)
      (width : tag.val + 2 = attempt.length + exit.length) :
      Row registers tag result (attempt ++ exit)

variable {registers : Registers} {tag : Fin 6} {result : Output} {history : History}

theorem Row.width (row : Row registers tag result history) : history.length = arity tag := by
  cases row with
  | success => rfl
  | failed cause exit width =>
    rw [List.length_append, ← width]
    have nonzero : tag.val ≠ 0 := by
      cases cause <;> cases exit <;> simp at width <;> omega
    simp [arity, nonzero]

theorem Row.sound (row : Row registers tag result history) :
    Script.Local (circuit registers) result history := by
  unfold circuit
  cases row with
  | success left right byte enough =>
    apply Script.Local.ask
    apply Script.Local.ask
    simp only [ite_eq_right (Nat.not_lt.mpr enough)]
    exact .ask (.ask (.pure _))
  | failed cause unwind _ =>
    have suffix := (exit_iff ..).mpr unwind
    cases cause with
    | first => exact .ask suffix
    | second => exact .ask (.ask suffix)
    | gas left right short =>
      apply Script.Local.ask
      apply Script.Local.ask
      simp only [ite_eq_left short]
      exact suffix
    | push left right enough =>
      apply Script.Local.ask
      apply Script.Local.ask
      simp only [ite_eq_right (Nat.not_lt.mpr enough)]
      exact .ask suffix

private theorem fault_tag {attempt exit : History} (cause : Failure registers attempt)
    (tail : Script.Local fault result exit) :
    ∃ tag, Row registers tag result (attempt ++ exit) := by
  have unwind := (exit_iff ..).mp tail
  have bounds : 3 ≤ attempt.length + exit.length ∧ attempt.length + exit.length ≤ 7 := by
    cases cause <;> cases unwind <;> simp
  exact ⟨⟨attempt.length + exit.length - 2, by omega⟩, .failed cause unwind (by simp; omega)⟩

theorem cover (run : Script.Local (circuit registers) result history) :
    ∃ tag, Row registers tag result history := by
  cases run with
  | @ask _ _ first _ _ rest =>
    cases first with
    | none => exact fault_tag .first rest
    | some left =>
      cases rest with
      | @ask _ _ second _ _ tail =>
        cases second with
        | none => exact fault_tag (.second left) tail
        | some right =>
          change Script.Local (if registers.gas < 3 then fault else
            .ask (.push (left + right)) fun (ok : Bool) =>
              if ok then dispatch {registers with gas := registers.gas - 3} else fault) _ _ at tail
          split at tail
          next short => exact fault_tag (.gas left right short) tail
          next paid =>
            cases tail with
            | @ask _ _ ok _ _ after =>
              cases ok with
              | false => exact fault_tag (.push left right (Nat.le_of_not_lt paid)) after
              | true =>
                cases after with
                | ask done =>
                  cases done
                  exact ⟨0, .success left right _ (Nat.le_of_not_lt paid)⟩

def choice : ZkEvm.Lowering.Choice Reply Registers Output 6 where
  arity := arity
  guard tag registers := Row registers tag
  relation tag registers := Row registers tag

theorem valid (crypto : Primitives) : choice.Valid (unitBody crypto (.opcode 1)) where
  sound _ _ _ _ row := by rw [circuit_eq]; exact Row.sound row
  cover _ _ _ run := by rw [circuit_eq] at run; exact cover run
  complete _ _ _ _ _ row := ⟨row, Row.width row⟩

def witness (crypto : Primitives) : Witness crypto (.opcode 1) Empty :=
  choice.implement _ (valid crypto) Unit

/-- Every accepted local invocation consumes one input, so even a
noncanonical witness uses exactly one visit. Resource work is separate. -/
theorem one_visit (crypto : Primitives) (claim : Lowering.Judgment Registers Output Unit)
    (packets : List (Lowering.Packet Reply Unit))
    (visits : List (witness crypto).table.Visit)
    (accepted : (witness crypto).table.realizes [claim] packets visits) :
    visits.length = 1 := by
  have length := accepted.2.1.length_eq
  change (visits.flatMap fun visit => [visit.2.1]).length = 1 at length
  suffices same : (visits.flatMap fun visit => [visit.2.1]).length = visits.length by
    exact same.symm.trans length
  clear length accepted
  induction visits <;> simp_all

end Add
end ZkEvm.EVM.Opcode
