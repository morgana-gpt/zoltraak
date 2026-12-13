import Integration.Projection
import ZkEvm.Offline
import ZkEvm.Registry

/-! Concrete instantiations of the projection theorem at the abstract component
    boundary. The service relation remains a private conjunct of the linked system. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open Dispatch

section Scoped
variable {S R L C K V X : Type} {n : Nat} [DecidableEq K] [DecidableEq C]
  (p : Plan S (Offline.Request C K V) R L n) (b : Context.Boundary S R (KV.Map K V))
  (legal : Edge S (Offline.Request C K V) R → Prop)

/-- Application authors supply the reference relation, local simulation and
    conformations. All manager and control-bus refinements are internal. -/
theorem fromReference
    (ref : Reference.Model S R X)
    (rel : X → Next S R × (Context.Control C × Scope.State (KV.Map K V)) → Prop)
    (opcodes : Reference.Local (Reference.messages b KV.step) legal ref rel)
    (planner : Planner S (Offline.Request C K V) R L (Fin n))
    (each : ∀ tag, p.soundAt legal tag)
    (cover : Covers legal p.variants planner)
    (init : ∀ s, planner.ok p.layout (.go s))
    (bound : Nat) :
    Bounded ref.accepts (linked p (Offline.services b) bound)
      (sourceBound p ⟨legal, (Reference.messages b KV.step).service⟩ planner bound) :=
  Exact.thenBounded (Reference.agreement _ _ opcodes)
    (toPermCS p (Projection.project p) _ planner each cover init
      (Offline.services b) (Offline.reference b) bound)

end Scoped

end ZkEvm.Integration
