import ZkEvm.IR.Context

/-! Honest frame assignment. Only the generator keeps this list of parents.
The lower checker accepts arbitrary advice subject to 'controlCode'. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context
variable {ReturnRecord RequestType : Type}

def name (before : Control ReturnRecord) : Command ReturnRecord RequestType → Event ReturnRecord RequestType
  | .act request => .act before.active request
  | .enter record => .enter before.active before.fresh record
  | .leave record outcome => .leave before.active (before.stack.head?.map Prod.fst |>.getD 0) record outcome

variable [DecidableEq ReturnRecord]

def resolve (limit : Nat) (before : Control ReturnRecord) :
    List (Command ReturnRecord RequestType) → Option (List (Event ReturnRecord RequestType))
  | [] => if before.active = 0 ∧ before.stack = [] then some [] else none
  | command :: commands => do
    let event := name before command
    let after ← move limit before event
    let rest ← resolve limit after commands
    return event :: rest

private theorem name_unique {limit : Nat} {before after : Control ReturnRecord} {event : Event ReturnRecord RequestType}
    (validMove : ctrl limit before event after) : name before (erase event) = event := by
  cases event <;> simp [ctrl, move] at validMove
  · simp [name, erase, validMove.1]
  · simp [name, erase, validMove.1.1, validMove.1.2.1]
  · simp [name, erase, validMove.1.1, validMove.1.2]

theorem resolve_iff (limit : Nat) (before : Control ReturnRecord) (commands : List (Command ReturnRecord RequestType))
    (events : List (Event ReturnRecord RequestType)) :
    resolve limit before commands = some events ↔
      events.map erase = commands ∧ ∃ finalControl, Run (ctrl limit) before events finalControl ∧ closed finalControl := by
  induction commands generalizing before events with
  | nil =>
    cases events with
    | nil =>
      simp only [resolve, List.map_nil, true_and]
      constructor
      · intro resolved; split at resolved
        · exact ⟨_, .nil _, by unfold closed; assumption⟩
        · contradiction
      · rintro ⟨_, path, done⟩; cases path; exact ite_eq_left done
    | cons => simp only [resolve, List.map_cons, List.cons_ne_nil, false_and]; split <;> simp
  | cons command commands inductionHypothesis =>
    simp only [resolve, bind, pure, Option.bind_eq_some_iff, Option.some.injEq]
    constructor
    · rintro ⟨after, first, tail, ok, rfl⟩
      obtain ⟨erases, finalControl, run, last⟩ := (inductionHypothesis after tail).mp ok
      exact ⟨by simp [erases]; cases command <;> rfl, finalControl, .cons first run, last⟩
    · rintro ⟨erases, finalControl, path, last⟩
      cases path with
      | nil => contradiction
      | @cons _ event after tail _ first rest =>
        obtain ⟨rfl, rfl⟩ := List.cons.inj erases
        rw [name_unique first]
        exact ⟨after, first, tail,(inductionHypothesis after tail).mpr ⟨rfl, finalControl, rest, last⟩, rfl⟩

variable {HotState Continuation ColdValue Key Value : Type} [DecidableEq HotState] [DecidableEq Continuation] [DecidableEq Key]

/-- Deterministically construct IR3 from an implicit trace. Invalid control
(stale returns, unclosed frames or depth overflow) fails before replay. -/
def generate (trace : IR4 HotState Continuation ColdValue Key Value) : Option Bundle :=
  (resolve trace.boundary.limit {} trace.commands).map (lower43 trace)

theorem generate_iff (trace : IR4 HotState Continuation ColdValue Key Value) :
    trace.accepts ↔ ∃ bundle, generate trace = some bundle ∧ bundle.ok := by
  constructor
  · rintro ⟨events, legalTraceProof⟩
    have resolved := (resolve_iff trace.boundary.limit {} trace.commands events).mpr ⟨legalTraceProof.1, legalTraceProof.2.1⟩
    exact ⟨_, by unfold generate; rw [resolved]; rfl,(lower43_iff trace events).mp legalTraceProof⟩
  · rintro ⟨bundle, generated, ok⟩
    obtain ⟨events, _, rfl⟩ := Option.map_eq_some_iff.mp generated
    exact ⟨events,(lower43_iff trace events).mpr ok⟩

end ZkEvm.IR
