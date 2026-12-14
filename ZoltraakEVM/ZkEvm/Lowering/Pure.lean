import ZkEvm.Lowering.Choice

/-! Pure subcalls are messages carrying both argument and result. A whole
batch of sibling calls can be checked in any order, with no mutable stack. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

variable {Input Output Candidate Argument Result Private : Type} {count : Nat}

/-- A batch has no distinguished ordering or invocation limit. -/
def batch (specification : Input → Prop) : Protocol Input where
  domain _ := True
  accepts inputs := ∀ input ∈ inputs, specification input

def graph (function : Argument → Result) (call : Argument × Result) : Prop :=
  call.2 = function call.1

abbrev PureWitness (function : Argument → Result) (Private : Type) :=
  Resource (batch (graph function)) Private

theorem pure_iff {function : Argument → Result} (implementation : PureWitness function Private)
    (argument : Argument) (result : Result) :
    implementation.table.accepts [(argument, result)] [] ↔ result = function argument := by
  rw [implementation.correct _ trivial]
  simp [batch, graph]

namespace Family
variable (family : Family Input Output Candidate count)
  (parent : Input → Prop) (child : Output → Prop)

/-- A local decomposition proof, valid for any implementation of the children. -/
structure Decomposes : Prop where
  sound : ∀ tag candidate, family.enabled tag candidate →
    (∀ call ∈ family.outputs candidate, child call) → parent (family.input candidate)
  complete : ∀ input, parent input → ∃ tag candidate,
    family.enabled tag candidate ∧ family.input candidate = input ∧
    ∀ call ∈ family.outputs candidate, child call

def decompose (proof : family.Decomposes parent child) :
    Reduction (batch parent) (batch child) Empty where
  table := family.table
  preserves := fun _ _ _ _ => trivial
  correct := by
    intro inputs _domain
    change (∃ outputs, family.table.accepts inputs outputs ∧ ∀ call ∈ outputs, child call) ↔
      ∀ input ∈ inputs, parent input
    constructor
    · rintro ⟨outputs, ⟨visits, valid, consumed, produced, _⟩, children⟩ input member
      obtain ⟨visit, present, inputMember⟩ := List.mem_flatMap.mp (consumed.mem_iff.mpr member)
      have same : input = family.input visit.2 := List.mem_singleton.mp inputMember
      rw [same]
      apply proof.sound visit.1 visit.2 ((family.valid_iff visit).mp (valid visit present))
      intro call used
      exact children call (produced.mem_iff.mp (List.mem_flatMap.mpr ⟨visit, present, used⟩))
    · clear _domain
      induction inputs with
      | nil => exact fun _ => ⟨[], ⟨[], by simp [Network.realizes]⟩, by simp⟩
      | cons input inputs inductionHypothesis =>
        rw [List.forall_mem_cons]
        rintro ⟨first, rest⟩
        obtain ⟨tag, candidate, enabled, rfl, children⟩ := proof.complete input first
        obtain ⟨outputs, ⟨visits, valid, consumed, produced, balanced⟩, remaining⟩ :=
          inductionHypothesis rest
        refine ⟨family.outputs candidate ++ outputs,
          ⟨(tag, candidate) :: visits, ?_, ?_, ?_, ?_⟩, ?_⟩
        · rw [List.forall_mem_cons]
          exact ⟨(family.valid_iff _).mpr enabled, valid⟩
        · exact consumed.cons _
        · exact List.Perm.append_left _ produced
        · exact balanced
        · exact List.forall_mem_append.mpr ⟨children, remaining⟩
end Family

/-- Several pure calls can be emitted by each component. The child witness
may itself have been assembled by this construction. -/
def parallel {ChildArgument ChildResult : Type}
    {function : Argument → Result} {child : ChildArgument → ChildResult}
    (family : Family (Argument × Result) (ChildArgument × ChildResult) Candidate count)
    (proof : family.Decomposes (graph function) (graph child))
    (children : PureWitness child Private) :
    PureWitness function (Empty ⊕ (ChildArgument × ChildResult) ⊕ Private) :=
  (family.decompose _ _ proof).install children

/-- No child calls are possible at a leaf. -/
def terminal : Resource (batch (fun _ : Empty => True)) Empty where
  table := {
    count := 0, Visit := Empty, tag := Empty.elim, sends := Fin.elim0,
    receives := Fin.elim0, ports := Empty.elim, check := Empty.elim }
  correct := by
    intro inputs _domain
    cases inputs with
    | nil => exact ⟨fun _ => by intro; simp, fun _ => ⟨[], by simp [Network.realizes]⟩⟩
    | cons impossible => exact nomatch impossible

structure PureChoice (Argument Result : Type) (count : Nat) where
  guard : Fin count → Argument → Prop
  relation : Fin count → Argument → Result → Prop

namespace PureChoice
variable (choice : PureChoice Argument Result count) (function : Argument → Result)

structure Valid : Prop where
  sound : ∀ tag argument result, choice.relation tag argument result → result = function argument
  cover : ∀ argument, ∃ tag, choice.guard tag argument
  complete : ∀ tag argument, choice.guard tag argument →
    choice.relation tag argument (function argument)

def implement (proof : choice.Valid function) : PureWitness function (Empty ⊕ Empty ⊕ Empty) :=
  let family : Family (Argument × Result) Empty (Argument × Result) count :=
    ⟨id, fun _ => [], fun _ => 0, fun tag call => choice.relation tag call.1 call.2⟩
  let localProof : family.Decomposes (graph function) (fun _ => True) := {
    sound := fun tag call enabled _ => proof.sound tag call.1 call.2 enabled.1
    complete := by
      rintro ⟨argument, result⟩ same
      change result = function argument at same
      subst result
      obtain ⟨tag, allowed⟩ := proof.cover argument
      exact ⟨tag, (argument, function argument), ⟨proof.complete _ _ allowed, rfl⟩,
        rfl, fun _ _ => trivial⟩ }
  (family.decompose _ _ localProof).install terminal
end PureChoice

macro "pure_conformations" : tactic =>
  `(tactic| refine ZkEvm.Lowering.PureChoice.Valid.mk ?_ ?_ ?_)
macro "parallel_calls" : tactic =>
  `(tactic| refine ZkEvm.Lowering.Family.Decomposes.mk ?_ ?_)

end ZkEvm.Lowering
