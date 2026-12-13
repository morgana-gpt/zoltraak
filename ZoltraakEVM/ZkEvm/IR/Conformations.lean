import ZkEvm.IR.Slices

/-! Application-defined fixed-port implementations of slice-aware IR4.
The program states the logical rule once. Families and variants are compiler data. -/
set_option autoImplicit false
namespace ZkEvm.IR.Slices
open Dispatch

structure Program (HotState Continuation ColdValue Key Value Result : Type) where
  boundary : Claim HotState Result → Boundary ColdValue Key Value
  rootInput : Claim HotState Result → List Value
  legal : Edge HotState (Command HotState Continuation ColdValue Key Value) Result → Prop

structure Implementation (HotState Continuation ColdValue Key Value Result Layout : Type)
    (variantCount : Nat) where
  components : Abstract.Program HotState (Command HotState Continuation ColdValue Key Value)
    Result Layout (Fin variantCount)
  planner : Planner HotState (Command HotState Continuation ColdValue Key Value)
    Result Layout (Fin variantCount)

variable {HotState Continuation ColdValue Key Value Result Layout : Type} {variantCount : Nat}
  (program : Program HotState Continuation ColdValue Key Value Result)
  (implementation : Implementation HotState Continuation ColdValue Key Value Result Layout variantCount)

/-- Per-tag soundness applies to every accepted choice. Coverage only requires
one honest choice at each admissible layout, including the initial layout. -/
def Valid : Prop :=
  (∀ tag, implementation.components.soundAt program.legal tag) ∧
  Covers program.legal implementation.components.variants implementation.planner ∧
  ∀ input, implementation.planner.ok implementation.components.layout (.go input)

/-- At an admissible layout the union of the variants must be the logical step.
Overlapping variants and distinct variants with equal port counts are allowed. -/
def LocalExact : Prop :=
  ∀ layout edge, implementation.planner.ok layout (.go edge.src) →
    (program.legal edge ↔ ∃ tag nextLayout,
      implementation.components.variants.check ⟨edge, layout, tag, nextLayout⟩ ∧
      implementation.planner.ok nextLayout edge.dst)

def SelectionCorrect : Prop :=
  Valid program implementation → LocalExact program implementation

def traceFor (claim : Claim HotState Result)
    (commands : List (Command HotState Continuation ColdValue Key Value)) :=
  Trace.mk (program.boundary claim) (program.rootInput claim) commands

variable [DecidableEq Key]

def service : Service HotState (Command HotState Continuation ColdValue Key Value) Result :=
  fun claim commands => ∃ events,
    Tagged.accepts (Rollback.compile (lower43 (traceFor program claim commands) events).body)

abbrev Row (HotState Continuation ColdValue Key Value Result Layout : Type) (variantCount : Nat) :=
  Bus.Row HotState (Command HotState Continuation ColdValue Key Value) Result Layout (Fin variantCount)

def tickets (claim : Claim HotState Result) (firstTag : Fin variantCount)
    (rows : List (Row HotState Continuation ColdValue Key Value Result Layout variantCount)) :
    Tagged.Bags (Bus.Ticket HotState Layout (Fin variantCount)) :=
  ⟨⟨claim.input, implementation.components.layout, firstTag, 0, 0⟩ ::
    rows.flatMap (fun row => Spine.outs (Bus.following row)), rows.map Bus.receipt⟩

/-- The verifier checks the actual tag, never a claimed decision of the planner.
The same commands feed numbered packets and the slice lowering. -/
def target (claim : Claim HotState Result) : Prop :=
  ∃ (firstTag : Fin variantCount) (rows : List (Row HotState Continuation ColdValue Key Value Result Layout variantCount)),
    (∀ row ∈ rows, implementation.components.variants.check row.visit) ∧
    ∃ commands events resourceBags,
      Rollback.compile (lower43 (traceFor program claim commands) events).body resourceBags ∧
      (Tagged.merge (tickets implementation claim firstTag rows)
        (Tagged.merge ⟨rows.flatMap Bus.payload, Bus.canonical commands claim.output⟩
          resourceBags)).balanced

def FusionCorrect : Prop :=
  ∀ claim, target program implementation claim ↔
    Bus.flat implementation.components.variants implementation.components.layout
      (service program) claim

variable [DecidableEq HotState] [DecidableEq Continuation]

def policy : Policy HotState (Command HotState Continuation ColdValue Key Value) Result :=
  ⟨program.legal, fun claim commands => accepts (traceFor program claim commands)⟩

/-- Open end-to-end theorem for the renewed path. No correctness obligations
for slices or rollback are assumed in this statement. -/
def Correct : Prop :=
  Valid program implementation → ∀ claim,
    source (policy program) claim ↔ target program implementation claim

end ZkEvm.IR.Slices
