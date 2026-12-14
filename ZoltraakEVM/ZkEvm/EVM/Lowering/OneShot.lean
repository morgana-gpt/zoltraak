import ZkEvm.EVM.Lowering.Profile
import ZkEvm.Lowering.Choice

set_option autoImplicit false
namespace ZkEvm.EVM.Ports

abbrev Output := Hot ⊕ Result
abbrev History := List (Sigma Reply)

/-- Unroll exactly the selected number of request/reply pairs. -/
def row {Answer : Type} : Nat → ScriptBody Answer → Answer → History → Prop
  | 0, .pure expected, result, events => result = expected ∧ events = []
  | n+1, .ask command next, result, events =>
    ∃ reply tail, events = ⟨command, reply⟩ :: tail ∧ row n (next reply) result tail
  | _, _, _, _ => False

theorem row_sound {Answer : Type} {width : Nat} {code : ScriptBody Answer} {result : Answer} {events : History}
    (checked : row width code result events) : Script.Local code result events := by
  induction width generalizing code events with
  | zero =>
    cases code <;> simp [row] at checked
    obtain ⟨rfl, rfl⟩ := checked
    constructor
  | succ width shorter =>
    cases code <;> simp [row] at checked
    obtain ⟨reply, tail, rfl, rest⟩ := checked
    exact .ask (shorter rest)

theorem row_complete {Answer : Type} {code : ScriptBody Answer} {result : Answer} {events : History}
    (ran : Script.Local code result events) : row events.length code result events := by
  induction ran with
  | pure => simp [row]
  | ask _ shorter => exact ⟨_, _, rfl, shorter⟩

def Profile.widths (profile : Profile) :=
  (profile.done ++ sums profile.failed [2,4]).eraseDups

def choice (crypto : Primitives) (dispatch : Dispatch) (profile : Profile) :
    Lowering.Choice Reply Registers Output profile.widths.length where
  arity tag := profile.widths.get tag
  guard tag _ _ events := events.length = profile.widths.get tag
  relation tag registers := row (profile.widths.get tag) (unitBody crypto dispatch registers)

private theorem fault_ports : Has (finish .fault) ⟨[2,4], [3]⟩ := by
  intro registers answer events ran
  cases ran with
  | @ask _ _ parent _ _ tail =>
    cases tail with
    | ask more =>
      cases parent with
      | root => cases more; exact .head _
      | suspended caller =>
        rcases caller with ⟨saved, resumeAt⟩
        cases resumeAt <;> cases more with
        | @ask _ _ ok _ _ rest =>
          cases ok
          · cases rest; exact .head _
          · cases rest with
            | ask final => cases final; exact .tail _ (.head _)

variable {crypto : Primitives} {dispatch : Dispatch} {profile : Profile}

theorem unit_width (bound : Has (dispatchBody crypto dispatch) profile)
    {registers : Registers} {result : Output} {events : History}
    (ran : Script.Local (unitBody crypto dispatch registers) result events) :
    events.length ∈ profile.widths := by
  unfold unitBody at ran
  obtain ⟨answer, history, trailer, rfl, action, projected⟩ := (Script.local_bind ..).mp ran
  rcases answer with _ | ⟨next, after⟩
  · cases projected
  have empty : trailer = [] := by cases next <;> cases projected <;> rfl
  subst trailer
  obtain ⟨outcome, before, unwind, rfl, start, recovery⟩ := (Script.local_bind ..).mp action
  have counted := bound _ _ _ start
  simp only [Profile.widths, List.mem_eraseDups, List.append_nil, List.mem_append]
  cases outcome with
  | ok pair => cases recovery; exact .inl (by simpa using counted)
  | error =>
    have extra : unwind.length ∈ [2,4] := fault_ports _ _ _ recovery
    rw [List.length_append]
    exact .inr (List.mem_flatMap.mpr ⟨_, counted, List.mem_map.mpr ⟨_, extra, rfl⟩⟩)

theorem valid (bound : Has (dispatchBody crypto dispatch) profile) :
    (choice crypto dispatch profile).Valid (unitBody crypto dispatch) where
  sound _ _ _ _ := row_sound
  cover _ _ _ ran := by
    obtain ⟨tag, same⟩ := List.mem_iff_get.mp (unit_width bound ran)
    exact ⟨tag, same.symm⟩
  complete tag registers result events ran enabled := by
    refine ⟨?_, enabled⟩
    change row (profile.widths.get tag) _ _ _
    change events.length = profile.widths.get tag at enabled
    rw [← enabled]
    exact row_complete ran

end ZkEvm.EVM.Ports
