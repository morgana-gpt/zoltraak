import ZkEvm.Lowering.Protocol

/-! One-shot conformation selection. Each tag has fixed arity. An honest
generator needs one enabled tag. A verifier must check any chosen tag. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

variable {Input Output Candidate Request Result State : Type} {Reply : Request → Type}
  {count : Nat}

/-- A component family consuming a single input and producing a list of
messages. Candidates may include arbitrary private witness data. -/
structure Family (Input Output Candidate : Type) (count : Nat) where
  input : Candidate → Input
  outputs : Candidate → List Output
  width : Fin count → Nat
  check : Fin count → Candidate → Prop

namespace Family
variable (family : Family Input Output Candidate count)

abbrev table : Network Input Output Empty where
  count := count
  Visit := Fin count × Candidate
  tag := Prod.fst
  sends := family.width
  receives _ := 1
  ports visit := {consume := [family.input visit.2], produce := family.outputs visit.2}
  check visit := family.check visit.1 visit.2

def enabled (tag : Fin count) (candidate : Candidate) : Prop :=
  family.check tag candidate ∧ (family.outputs candidate).length = family.width tag

theorem valid_iff (visit : Fin count × Candidate) :
    family.table.valid visit ↔ family.enabled visit.1 visit.2 := by
  simp [Network.valid, enabled]

theorem single (input : Input) (outputs : List Output) :
    family.table.accepts [input] outputs ↔
      ∃ tag candidate, family.enabled tag candidate ∧ family.input candidate = input ∧
        outputs.Perm (family.outputs candidate) := by
  constructor
  · rintro ⟨visits, checks, consumed, produced, _⟩
    have one := consumed.eq_singleton
    cases visits with
    | nil => contradiction
    | cons visit rest =>
      cases rest with
      | cons => simp [table] at one
      | nil =>
        exact ⟨visit.1, visit.2, (family.valid_iff visit).mp (checks visit (by simp)),
          (List.cons.inj one).1, by simpa using produced.symm⟩
  · rintro ⟨tag, candidate, enabled, rfl, outputsMatch⟩
    refine ⟨[(tag, candidate)], ?_, .refl _, ?_, .refl _⟩
    · simpa only [List.forall_mem_singleton] using (family.valid_iff (tag, candidate)).mpr enabled
    · simpa using outputsMatch.symm

end Family

/-- A conformation checks one whole completed transcript. Helpers with
unbounded histories can instead supply an arbitrary FunctionWitness. -/
structure Choice (Reply : Request → Type) (Input Result : Type) (count : Nat) where
  arity : Fin count → Nat
  guard : Fin count → Input → Result → List (Sigma Reply) → Prop
  relation : Fin count → Input → Result → List (Sigma Reply) → Prop

namespace Choice
variable (choice : Choice Reply Input Result count) (function : FunctionIR Reply Input Result)

def family (State : Type) : Family (Judgment Input Result State) (Packet Reply State)
    (Judgment Input Result State × List (Sigma Reply)) count where
  input := Prod.fst
  outputs candidate := packets candidate.1 candidate.2
  width tag := choice.arity tag + 1
  check tag candidate := choice.relation tag candidate.1.argument candidate.1.result candidate.2

structure Valid : Prop where
  sound : ∀ tag argument result history, choice.relation tag argument result history →
    Script.Local (function argument) result history
  cover : ∀ argument result history, Script.Local (function argument) result history →
    ∃ tag, choice.guard tag argument result history
  complete : ∀ tag argument result history, Script.Local (function argument) result history →
    choice.guard tag argument result history →
    choice.relation tag argument result history ∧ history.length = choice.arity tag

def implement (proof : choice.Valid function) (State : Type) :
    FunctionWitness function State Empty where
  table := (choice.family State).table
  correct := by
    intro claim messages
    rw [Family.single]
    constructor
    · rintro ⟨tag, ⟨candidate, history⟩, ⟨checked, _⟩, same, perm⟩
      change candidate = claim at same
      subst candidate
      exact ⟨history, proof.sound tag _ _ _ checked, perm⟩
    · rintro ⟨history, execution, perm⟩
      obtain ⟨tag, allowed⟩ := proof.cover _ _ _ execution
      obtain ⟨checked, width⟩ := proof.complete _ _ _ _ execution allowed
      refine ⟨tag, (claim, history), ⟨checked, ?_⟩, rfl, perm⟩
      simp [family, packets, Bus.canonical, width]

end Choice

/-- Leaves the local soundness, guard coverage and guarded completeness goals. -/
macro "one_shot" : tactic =>
  `(tactic| refine ZkEvm.Lowering.Choice.Valid.mk ?_ ?_ ?_)

end ZkEvm.Lowering
