import ZkEvm.Calls

/-! Scoped services with disjoint actions can be checked independently.
    In particular, an idle service must still replay every checkpoint. -/
set_option autoImplicit false
namespace ZkEvm.Scope
open Evm
variable {A B D E : Type}

/-- A local action operates on one coordinate and preserves the other. -/
def interleave (left : Step A D) (right : Step B E) : Step (A × B) (D ⊕ E)
  | (a,b), .inl d, (a',b') => left a d a' ∧ b' = b
  | (a,b), .inr e, (a',b') => a' = a ∧ right b e b'

private theorem emptyRun {s t : A} {base : Step A D} :
    Run base s [] t ↔ s = t := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem firstStep {s t : A} {base : Step A D} {x : D} {xs : List D} :
    Run base s (x :: xs) t ↔ ∃ u, base s x u ∧ Run base u xs t := by
  constructor
  · intro h; cases h with | cons a b => exact ⟨_, a, b⟩
  · rintro ⟨_,a,b⟩; exact .cons a b

private theorem firstAct {a : A} {saved : List A} {t : State A}
    {base : Step A D} {x : D} {xs : List (Cmd D)} :
    Run (step base) ⟨a,saved⟩ (.act x :: xs) t ↔
      ∃ u, base a x u ∧ Run (step base) ⟨u,saved⟩ xs t := by
  rw [firstStep]
  constructor
  · rintro ⟨⟨u,rest⟩, ⟨ok,same⟩, run⟩
    change rest = saved at same
    exact ⟨u,ok,same ▸ run⟩
  · rintro ⟨u,ok,run⟩; exact ⟨⟨u,saved⟩,⟨ok,rfl⟩,run⟩

/-- Induct over the remaining commands. Each saved snapshot has both
    coordinates and the common stack must be empty at termination. -/
theorem projectRun (left : Step A D) (right : Step B E)
    (a a' : A) (b b' : B) (saved : List (A × B)) (xs : List (Cmd (D ⊕ E))) :
    Run (step (interleave left right)) ⟨(a,b), saved⟩ xs ⟨(a',b'), []⟩ ↔
      Run (step left) ⟨a, saved.map Prod.fst⟩ (xs.flatMap (projectCmd Sum.getLeft?)) ⟨a', []⟩ ∧
      Run (step right) ⟨b, saved.map Prod.snd⟩ (xs.flatMap (projectCmd Sum.getRight?)) ⟨b', []⟩ := by
  induction xs generalizing a b saved with
  | nil => simp [emptyRun, and_assoc, and_left_comm, and_comm]
  | cons x xs ih =>
    cases x with
    | save => simp [projectCmd, firstStep, step, ih]
    | release | restore => cases saved <;> simp [projectCmd, firstStep, step, ih]
    | act op =>
      cases op <;> simp [projectCmd, Sum.getLeft?, Sum.getRight?, firstAct, Prod.exists,
        interleave, ih, and_assoc, exists_and_left]
      · constructor
        · rintro ⟨x, ok, l, r⟩; exact ⟨⟨x, ok, l⟩, r⟩
        · rintro ⟨⟨x, ok, l⟩, r⟩; exact ⟨x, ok, l, r⟩
      · constructor
        · rintro ⟨x, ok, l, r⟩; exact ⟨l, x, ok, r⟩
        · rintro ⟨l, x, ok, r⟩; exact ⟨x, ok, l, r⟩

theorem split (left : Step A D) (right : Step B E) (a a' : A) (b b' : B)
    (xs : List (Cmd (D ⊕ E))) :
    accepts (interleave left right) (a,b) xs (a',b') ↔
      accepts left a (xs.flatMap (projectCmd Sum.getLeft?)) a' ∧
      accepts right b (xs.flatMap (projectCmd Sum.getRight?)) b' :=
  projectRun left right a a' b b' [] xs
end ZkEvm.Scope

namespace ZkEvm.Evm

theorem worldSplit {B E : Type} (other : Step B E) : WorldSplit other := by
  intro m b ops m' b'
  have eq : worldStep other = Scope.interleave KV.step other := by
    funext s op t
    cases s; cases t; cases op <;> rfl
  rw [eq]
  exact Scope.split KV.step other m m' b b' ops

end ZkEvm.Evm
