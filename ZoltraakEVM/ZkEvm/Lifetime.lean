import ZkEvm.Reference
import ZkEvm.Calls

/-! Service combinators. Each leg observes a deterministic projection of the same
    completed events. The service state stays out of component input ports. -/
set_option autoImplicit false
namespace ZkEvm
namespace Reference.Manager

variable {S R E G H A : Type}

/-- No scheduling choice. Both legs advance on this occurrence, including duplicates. -/
def both (a : Manager S E R G) (b : Manager S E R H) : Manager S E R (G × H) where
  start q := (a.start q, b.start q)
  step s e t := a.step s.1 e t.1 ∧ b.step s.2 e t.2
  finish q t := a.finish q t.1 ∧ b.finish q t.2

theorem both_run (a : Manager S E R G) (b : Manager S E R H)
    (s t : G × H) (es : List E) :
    Run (a.both b).step s es t ↔ Run a.step s.1 es t.1 ∧ Run b.step s.2 es t.2 := by
  induction es generalizing s with
  | nil =>
    constructor
    · intro h; cases h; exact ⟨.nil _, .nil _⟩
    · rintro ⟨h,g⟩
      have same {X : Type} {f : Step X E} {x y} (u : Run f x [] y) : x = y := by
        cases u; rfl
      rw [Prod.ext (same h) (same g)]
      exact .nil _
  | cons e es ih =>
    constructor
    · intro h
      cases h with
      | cons first rest =>
        obtain ⟨l,r⟩ := (ih _).mp rest
        exact ⟨.cons first.1 l, .cons first.2 r⟩
    · rintro ⟨l,r⟩
      cases l with
      | cons f fs =>
        cases r with
        | cons g gs => exact Run.cons (t := (_, _)) ⟨f,g⟩ ((ih _).mpr ⟨fs,gs⟩)

theorem both_iff (a : Manager S E R G) (b : Manager S E R H) (q : Claim S R)
    (es : List E) :
    (a.both b).service q es ↔ a.service q es ∧ b.service q es := by
  constructor
  · rintro ⟨t, run, l, r⟩
    obtain ⟨x,y⟩ := (both_run a b _ _ _).mp run
    exact ⟨⟨_,x,l⟩, ⟨_,y,r⟩⟩
  · rintro ⟨⟨x, u, l⟩,⟨y, v, r⟩⟩
    exact ⟨(x,y), (both_run a b _ _ _).mpr ⟨u,v⟩, l,r⟩

def project (m : Manager S A R G) (emit : E → List A) : Manager S E R G where
  start := m.start
  step s e t := Run m.step s (emit e) t
  finish := m.finish

theorem project_run (m : Manager S A R G) (emit : E → List A) (s t : G) (es : List E) :
    Run (m.project emit).step s es t ↔ Run m.step s (es.flatMap emit) t := by
  induction es generalizing s with
  | nil =>
    constructor <;> intro h <;> cases h <;> exact .nil _
  | cons e es ih =>
    rw [List.flatMap_cons]
    constructor
    · intro h
      cases h with
      | cons f fs => exact Run.append f ((ih _).mp fs)
    · intro h
      obtain ⟨u, l, r⟩ := Run.splitAt _ _ h
      exact .cons l ((ih _).mpr r)

theorem project_iff (m : Manager S A R G) (emit : E → List A)
    (q : Claim S R) (es : List E) :
    (m.project emit).service q es ↔ m.service q (es.flatMap emit) :=
  exists_congr fun _ => and_congr (project_run _ _ _ _ _) Iff.rfl

end Reference.Manager

namespace Lifetime
open Reference Context
variable {S R A G K E : Type}

/-- Global lifetime. The caller supplies both boundary bindings. -/
def global (initial : Claim S R → G) (base : Step G A)
    (post : Claim S R → G → Prop) : Manager S A R G :=
  ⟨initial,base,post⟩

/-- Reversible lifetime. The implicit root closes once, at the public result. -/
def rollback (initial : Claim S R → G) (base : Step G A)
    (why : R → Exit) (post : Claim S R → G → Prop) : Manager S (Scope.Cmd A) R (Scope.State G) where
  start q := ⟨initial q, [initial q]⟩
  step := Scope.step base
  finish q t := ∃ w, Scope.step base t (why q.output).close ⟨w, []⟩ ∧ post q w

def bracket (xs : List (Scope.Cmd A)) (why : Exit) : List (Scope.Cmd A) :=
  [.save] ++ xs ++ [why.close]

theorem rollback_iff (initial : Claim S R → G) (base : Step G A)
    (why : R → Exit) (post : Claim S R → G → Prop) (q : Claim S R) (xs : List (Scope.Cmd A)) :
    (rollback initial base why post).service q xs ↔
      ∃ w, Scope.accepts base (initial q) (bracket xs (why q.output)) w ∧ post q w := by
  constructor
  · rintro ⟨t, run, w, last, ok⟩
    exact ⟨w, Run.cons (t := (⟨initial q, [initial q]⟩ : Scope.State G)) (by simp [Scope.step])
      (run.append (.cons last (.nil _))), ok⟩
  · rintro ⟨w, run, ok⟩
    unfold Scope.accepts bracket at run
    cases run with
    | cons first tail =>
      simp [Scope.step] at first
      subst_vars
      obtain ⟨t, run, last⟩ := Run.splitAt xs [(why q.output).close] tail
      cases last with
      | cons close done => cases done; exact ⟨t,run,w,close,ok⟩

/-- Checkpoints survive projection even if there are no selected actions. -/
def reversible (select : E → Option A) (e : Event K E) : List (Scope.Cmd A) :=
  Evm.projectCmd select (effect e)

def actions (select : E → Option A) : Event K E → List A
  | .act _ e => (select e).toList
  | _ => []

end Lifetime
end ZkEvm
