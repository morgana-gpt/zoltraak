import ZkEvm.IR.Levels

/-! Resolve implicit local names to frame IDs. The lower checker carries
only the active and fresh IDs and depth. A private Stacklet authenticates
the whole return record, including the suspended hot state. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context

inductive Command (ReturnRecord RequestType : Type) where
  | act (request : RequestType)
  | enter (saved : ReturnRecord)
  | leave (saved : ReturnRecord) (outcome : Exit)

variable {ReturnRecord RequestType : Type}

def erase : Event ReturnRecord RequestType → Command ReturnRecord RequestType
  | .act _ request => .act request
  | .enter _ _ record => .enter record
  | .leave _ _ record outcome => .leave record outcome

def calls : Event ReturnRecord RequestType → List (Stack.Op (Nat × ReturnRecord))
  | .act .. => []
  | .enter parentId _ record => [.replace [] [(parentId, record)]]
  | .leave _ parentId record _ => [.replace [(parentId, record)] []]

def cursor (control : Control ReturnRecord) : Cursor := ⟨control.active, control.fresh, control.stack.length⟩

def route (limit : Nat) : Step Cursor (Event ReturnRecord RequestType)
  | before, .act frameId _, after => before.active = frameId ∧ after = before
  | before, .enter parentId frameId _, after => before.active = parentId ∧ before.fresh = frameId ∧ before.depth < limit ∧
      after = ⟨frameId, frameId+1, before.depth+1⟩
  | before, .leave frameId parentId _ _, after => before.active = frameId ∧ 0 < before.depth ∧ after = ⟨parentId, before.fresh, before.depth-1⟩

variable [DecidableEq ReturnRecord] {limit : Nat}

private theorem splitStep (before : Control ReturnRecord) (event : Event ReturnRecord RequestType)
    (after : Cursor) (returnStack : List (Nat × ReturnRecord)) :
    route limit (cursor before) event after ∧ Run Stack.step before.stack (calls event) returnStack ↔
    ∃ finalControl, ctrl limit before event finalControl ∧ cursor finalControl = after ∧ finalControl.stack = returnStack := by
  rcases before with ⟨active, fresh, stack⟩
  cases event with
  | act =>
    simp [route, cursor, calls, Log.empty, ctrl, move]
    grind
  | enter =>
    simp [route, cursor, calls, Log.head, Log.empty, Stack.step, ctrl, move]
    grind
  | leave =>
    cases stack <;> simp [route, cursor, calls, Log.head, Log.empty, Stack.step, ctrl, move]
    grind

theorem splitRun (before : Control ReturnRecord) (events : List (Event ReturnRecord RequestType))
    (after : Cursor) (returnStack : List (Nat × ReturnRecord)) :
    Run (route limit) (cursor before) events after ∧ Run Stack.step before.stack (events.flatMap calls) returnStack ↔
    ∃ finalControl, Run (ctrl limit) before events finalControl ∧ cursor finalControl = after ∧ finalControl.stack = returnStack := by
  induction events generalizing before with
  | nil =>
    constructor
    · rintro ⟨controlRun, stackRun⟩; cases controlRun; cases stackRun; exact ⟨_, .nil _, rfl, rfl⟩
    · rintro ⟨_, controlRun, rfl, rfl⟩; cases controlRun; exact ⟨.nil _, .nil _⟩
  | cons event events inductionHypothesis =>
    rw [List.flatMap_cons]
    constructor
    · rintro ⟨path, run⟩
      cases path with
      | cons first tail =>
        obtain ⟨intermediateStack, stackStep, stackTail⟩ := Run.splitAt (calls event) (events.flatMap calls) run
        obtain ⟨intermediateControl, one, rfl, rfl⟩ := (splitStep before event _ intermediateStack).mp ⟨first, stackStep⟩
        obtain ⟨finalControl, rest, cursorMatches, stackMatches⟩ := (inductionHypothesis intermediateControl).mp ⟨tail, stackTail⟩
        exact ⟨finalControl, .cons one rest, cursorMatches, stackMatches⟩
    · rintro ⟨finalControl, path, cursorMatches, last⟩
      cases path with
      | cons first tail =>
        obtain ⟨head, firstStackRun⟩ := (splitStep before event _ _).mpr ⟨_, first, rfl, rfl⟩
        obtain ⟨rest, remainingStackRun⟩ := (inductionHypothesis _).mpr ⟨finalControl, tail, cursorMatches, last⟩
        exact ⟨.cons head rest, firstStackRun.append remainingStackRun⟩

def controlCode (limit : Nat) (events : List (Event ReturnRecord RequestType)) : IR3 (StackToken (Nat × ReturnRecord)) :=
  .choose (fun finalCursor => Run (route limit) {} events finalCursor ∧ finalCursor.active = 0 ∧ finalCursor.depth = 0)
    fun _ => .stack (by decide) (events.flatMap calls)

theorem control_iff (limit : Nat) (events : List (Event ReturnRecord RequestType)) :
    validControl limit events ↔ holds (controlCode limit events) := by
  constructor
  · rintro ⟨finalControl, path, active, empty⟩
    obtain ⟨cursorRun, stackRun⟩ := (splitRun {} events _ _).mpr ⟨finalControl, path, rfl, rfl⟩
    exact ⟨_, ⟨cursorRun, active, by simp [cursor, empty]⟩, _, stackRun⟩
  · rintro ⟨finalCursor, ⟨cursorRun, active, depth⟩, returnStack, stackRun⟩
    obtain ⟨finalControl, path, rfl, _⟩ := (splitRun {} events finalCursor returnStack).mp ⟨cursorRun, stackRun⟩
    exact ⟨finalControl, path, active, List.length_eq_zero_iff.mp depth⟩

end ZkEvm.IR
