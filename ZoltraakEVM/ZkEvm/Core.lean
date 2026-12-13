import Std

/-! A service observes a sequence of completed requests, including all read replies.
    A hidden representation may stutter or execute many primitive steps per request. -/
set_option autoImplicit false
namespace ZkEvm

abbrev Step (S E : Type) := S → E → S → Prop

variable {S E T : Type}

inductive Run (step : Step S E) : S → List E → S → Prop
  | nil (s) : Run step s [] s
  | cons {s e t es u} : step s e t → Run step t es u → Run step s (e :: es) u

theorem Run.append {step : Step S E} {s t u : S} {xs ys : List E}
    (a : Run step s xs t) (b : Run step t ys u) : Run step s (xs ++ ys) u := by
  induction a with
  | nil => exact b
  | cons h _ ih => exact .cons h (ih b)

/-- Both directions preserve precisely the same request and response.
    Hidden state can contain garbage, cursors and adversarial hints. -/
structure Simulation (spec : Step S E) (impl : Step T E) (rep : S → T → Prop) : Prop where
  sound : ∀ {s t e t'}, rep s t → impl t e t' → ∃ s', spec s e s' ∧ rep s' t'
  complete : ∀ {s t e s'}, rep s t → spec s e s' → ∃ t', impl t e t' ∧ rep s' t'

namespace Simulation
variable {spec : Step S E} {impl : Step T E} {rep : S → T → Prop}

theorem decode (h : Simulation spec impl rep) {s t t' es}
    (r : rep s t) (run : Run impl t es t') :
    ∃ s', Run spec s es s' ∧ rep s' t' := by
  induction run generalizing s with
  | nil => exact ⟨_, .nil _, r⟩
  | cons a _ ih =>
    obtain ⟨m, first, next⟩ := h.sound r a
    obtain ⟨u, tail, last⟩ := ih next
    exact ⟨u, .cons first tail, last⟩

theorem encode (h : Simulation spec impl rep) {s t s' es}
    (r : rep s t) (run : Run spec s es s') :
    ∃ t', Run impl t es t' ∧ rep s' t' := by
  induction run generalizing t with
  | nil => exact ⟨_, .nil _, r⟩
  | cons a _ ih =>
    obtain ⟨m, first, next⟩ := h.complete r a
    obtain ⟨u, tail, last⟩ := ih next
    exact ⟨u, .cons first tail, last⟩

theorem replace (h : Simulation spec impl rep) {s t} (r : rep s t)
    (post : S → Prop) (finish : T → Prop)
    (observe : ∀ a b, rep a b → (post a ↔ finish b)) (es : List E) :
    (∃ b, Run impl t es b ∧ finish b) ↔ (∃ a, Run spec s es a ∧ post a) := by
  constructor
  · rintro ⟨b, run, ok⟩
    obtain ⟨a, hrun, last⟩ := h.decode r run
    exact ⟨a, hrun, (observe a b last).mpr ok⟩
  · rintro ⟨a, run, ok⟩
    obtain ⟨b, hrun, last⟩ := h.encode r run
    exact ⟨b, hrun, (observe a b last).mp ok⟩
end Simulation

/-- At a global boundary the implementor can use an offline permutation argument.
    There need not be an online representation relation. -/
abbrev Contract (I : Type) := I → Prop

structure Exact {I : Type} (high low : Contract I) : Prop where
  sound : ∀ i, low i → high i
  complete : ∀ i, high i → low i

theorem Exact.trans {I : Type} {a b c : Contract I} (ab : Exact a b) (bc : Exact b c) :
    Exact a c :=
  ⟨fun i h => ab.sound i (bc.sound i h), fun i h => bc.complete i (ab.complete i h)⟩

/-- Capacity is an honest-witness condition. It cannot restrict the adversary
    beyond checks actually made by the accepting relation. -/
structure Bounded {I : Type} (high low fits : Contract I) : Prop where
  sound : ∀ i, low i → high i
  complete : ∀ i, high i → fits i → low i

theorem Exact.thenBounded {I : Type} {a b c fits : Contract I}
    (ab : Exact a b) (bc : Bounded b c fits) : Bounded a c fits :=
  ⟨fun i h => ab.sound i (bc.sound i h), fun i h => bc.complete i (ab.complete i h)⟩

end ZkEvm
