import ZkEvm.Core

/-! A finite opcode body can branch on replies. State lives behind the handler.
    The executable generator and the relation exposed to a component share the
    same code. Loops and inter-component calls belong to the outer machine. -/
set_option autoImplicit false
namespace ZkEvm.Script

variable {Q : Type} {Answer : Q → Type} {R T S : Type}

/-- Reject an ill-formed witness. A legal EVM fault is an ordinary result. -/
inductive Code (Answer : Q → Type) (R : Type) where
  | pure (result : R)
  | ask (q : Q) (next : Answer q → Code Answer R)
  | reject

def Code.bind (p : Code Answer R) (f : R → Code Answer T) : Code Answer T :=
  match p with
  | .pure r => f r
  | .ask q k => .ask q fun a => (k a).bind f
  | .reject => .reject

instance : Monad (Code Answer) where
  pure := Code.pure
  bind := Code.bind

def request (q : Q) : Code Answer (Answer q) := .ask q .pure

abbrev Handler (Answer : Q → Type) (S : Type) := (q : Q) → S → Option (Answer q × S)

/-- Execute once, recording each request together with its answer. -/
def run (h : Handler Answer S) (s : S) (p : Code Answer R) :
    Option (R × S × List (Sigma Answer)) :=
  match p with
  | .pure r => some (r, s, [])
  | .reject => none
  | .ask q k => do
    let (a, u) ← h q s
    let (r, t, es) ← run h u (k a)
    return (r, t, ⟨q, a⟩ :: es)

/-- The local component can only see its own ports. No constructor allows
    dropping a request or extending the trace beyond the return point. -/
inductive Local : Code Answer R → R → List (Sigma Answer) → Prop where
  | pure (r) : Local (.pure r) r []
  | ask {q : Q} {k : Answer q → Code Answer R} {a r es} :
    Local (k a) r es → Local (.ask q k) r (⟨q,a⟩ :: es)

/-- Sequential subroutines have exactly adjacent port ranges. -/
theorem local_bind (p : Code Answer R) (f : R → Code Answer T) (t : T)
    (es : List (Sigma Answer)) :
    Local (p >>= f) t es ↔
      ∃ r xs ys, es = xs ++ ys ∧ Local p r xs ∧ Local (f r) t ys := by
  change Local (p.bind f) t es ↔ _
  induction p generalizing es with
  | pure r =>
    constructor
    · intro ok
      exact ⟨r, [], es, rfl, .pure _, ok⟩
    · rintro ⟨_, _, _, rfl, done, ok⟩
      cases done
      exact ok
  | reject =>
    constructor
    · intro h
      cases h
    · rintro ⟨_, _, _, _, h, _⟩
      cases h
  | ask q k ih =>
    rw [Code.bind]
    constructor
    · intro h
      cases h with
      | @ask _ _ a _ tail sub =>
        obtain ⟨r,xs,ys,rfl,first,last⟩ := (ih a tail).mp sub
        exact ⟨r, ⟨q,a⟩ :: xs, ys, rfl, .ask first, last⟩
    · rintro ⟨r, xs, ys, rfl, first, last⟩
      cases first with
      | @ask _ _ a _ tail sub =>
        exact .ask ((ih a _).mpr ⟨r, tail, ys, rfl, sub, last⟩)

def step (h : Handler Answer S) : Step S (Sigma Answer) :=
  fun s e t => h e.1 s = some (e.2, t)

/-- Acceptance and witness generation agree on the full transcript, including
    intermediate replies, the number of requests and the final state. -/
theorem coupled (h : Handler Answer S) (s : S) (p : Code Answer R) (r : R) (t : S)
    (es : List (Sigma Answer)) :
    run h s p = some (r,t,es) ↔ Local p r es ∧ Run (step h) s es t := by
  constructor
  · induction p generalizing s es with
    | pure v =>
      simp [run]
      rintro rfl rfl rfl
      exact ⟨.pure _, .nil _⟩
    | reject => simp [run]
    | ask q k ih =>
      cases first : h q s with
      | none => simp [run, first]
      | some pair =>
        obtain ⟨a,u⟩ := pair
        cases rest : run h u (k a) with
        | none => simp [run, first, rest]
        | some triple =>
          obtain ⟨v,w,xs⟩ := triple
          simp [run, first, rest]
          rintro rfl rfl rfl
          obtain ⟨loc,svc⟩ := ih a u xs rest
          exact ⟨.ask loc, .cons first svc⟩
  · rintro ⟨loc,svc⟩
    induction loc generalizing s with
    | pure =>
      cases svc
      rfl
    | @ask q k a r es _ ih =>
      cases svc with
      | @cons _ _ u _ _ first rest =>
        change h q s = some (a,u) at first
        simp [run, first, ih u rest]

theorem deterministic {h : Handler Answer S} {s t u : S} {p : Code Answer R}
    {r r' : R} {es fs : List (Sigma Answer)}
    (a : Local p r es ∧ Run (step h) s es t) (b : Local p r' fs ∧ Run (step h) s fs u) :
    r = r' ∧ t = u ∧ es = fs := by
  have eq := ((coupled _ _ _ _ _ _).mpr a).symm.trans ((coupled _ _ _ _ _ _).mpr b)
  simpa using eq

section Wire
variable {E : Type} (emit : Sigma Answer → E)

/-- A component's relation over the actual service events. -/
def ports (p : Code Answer R) (r : R) (xs : List E) : Prop :=
  ∃ es, Local p r es ∧ es.map emit = xs

/-- Prove one rewrite per request. There is no separate proof per control path. -/
theorem ports_iff (h : Handler Answer S) (base : Step S E)
    (law : ∀ s e t, step h s e t ↔ base s (emit e) t)
    (s : S) (p : Code Answer R) (r : R) (t : S) (xs : List E) :
    ports emit p r xs ∧ Run base s xs t ↔
      ∃ es, run h s p = some (r,t,es) ∧ es.map emit = xs := by
  have replay (es : List (Sigma Answer)) (a : S) :
      Run (step h) a es t ↔ Run base a (es.map emit) t := by
    induction es generalizing a with
    | nil => constructor <;> intro u <;> cases u <;> exact .nil _
    | cons e es ih =>
      rw [List.map_cons]
      constructor
      · intro u; cases u with
        | cons f rest => exact .cons ((law _ _ _).mp f) ((ih _).mp rest)
      · intro u; cases u with
        | cons f rest => exact .cons ((law _ _ _).mpr f) ((ih _).mpr rest)
  constructor
  · rintro ⟨⟨es, loc, rfl⟩, ok⟩
    exact ⟨es, (coupled _ _ _ _ _ _).mpr ⟨loc, (replay es s).mpr ok⟩, rfl⟩
  · rintro ⟨es, result, rfl⟩
    obtain ⟨loc, ok⟩ := (coupled _ _ _ _ _ _).mp result
    exact ⟨⟨es,loc,rfl⟩,(replay es s).mp ok⟩
end Wire

end ZkEvm.Script
