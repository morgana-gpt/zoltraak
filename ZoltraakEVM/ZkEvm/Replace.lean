import ZkEvm.Journal
import ZkEvm.Components

/-! A complete substitution example for two independent state managers.
    The two local obligations are explicit hypotheses. -/
set_option autoImplicit false
namespace ZkEvm
variable {K V C S R L Tag E : Type}

namespace Journal

def accepts [DecidableEq K] (start : KV.Map K V) (ops : List (Scope.Cmd (KV.Op K V)))
    (post : KV.Map K V → Prop) : Prop :=
  ∃ t, Run (step KV.step) (start, {}) ops t ∧ t.2.cuts = [] ∧ post t.1

theorem service [DecidableEq K] (h : Correct K V) (start : KV.Map K V)
    (ops : List (Scope.Cmd (KV.Op K V))) (post : KV.Map K V → Prop) :
    (∃ w, Scope.accepts KV.step start ops w ∧ post w) ↔ accepts start ops post := by
  constructor
  · rintro ⟨w, run, ok⟩
    obtain ⟨t, low, same⟩ := Simulation.encode h (initial start) run
    obtain ⟨now, _, _, snapshots⟩ := same
    have empty : t.2.cuts = [] := by simpa using snapshots.symm
    exact ⟨t, low, empty, now ▸ ok⟩
  · rintro ⟨t, low, empty, ok⟩
    obtain ⟨⟨w, saved⟩, run, same⟩ := Simulation.decode h (initial start) low
    obtain ⟨now, _, _, snapshots⟩ := same
    have nil : saved = [] := by simpa [empty] using snapshots
    subst saved
    change w = t.1 at now
    exact ⟨w, run, now.symm ▸ ok⟩
end Journal

namespace Context

def acceptsIndexed (limit : Nat) (xs : List (Event C E)) : Prop :=
  ∃ t, Run (indexed limit) ({}, fun _ => none) xs t ∧ t.1.active = 0 ∧ t.1.depth = 0

theorem indexedService [DecidableEq C] (limit : Nat) (h : IndexedCorrect C E limit)
    (xs : List (Event C E)) : validControl limit xs ↔ acceptsIndexed limit xs := by
  have init : rep ({} : Control C) ({}, fun _ => none) := by simp [rep]
  apply Iff.symm
  apply Simulation.replace h init closed (fun t => t.1.active = 0 ∧ t.1.depth = 0)
  intro a b r
  simp [r.1, closed]

end Context

/-- A caller has no proof obligation below this theorem. The control and
    journal proofs quantify over operations, independent of the program. -/
theorem replaceManagers [DecidableEq K] [DecidableEq C]
    (p : Abstract.Program S (Context.Event C (KV.Op K V)) R L Tag)
    (b : Context.Boundary S R (KV.Map K V))
    (hc : Context.IndexedCorrect C (KV.Op K V) b.limit) (hj : Journal.Correct K V) :
    Exact (p.accepts (Context.services b KV.step))
      (p.accepts (Context.link (Context.acceptsIndexed b.limit)
        (fun q ops => Journal.accepts (b.initial q) ops (b.final q)) b.outcome)) :=
  swapService _ _ (Context.linkCorrect b KV.step _ _
    (Context.indexedService _ hc) (fun q ops => Journal.service hj (b.initial q) ops (b.final q)))

end ZkEvm
