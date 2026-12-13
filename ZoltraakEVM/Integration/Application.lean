import Integration.Projection
import ZkEvm.Offline
import ZkEvm.Registry
import ZkEvm.LoadProof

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

namespace Load
open Evm Example

/-- Component zero is boot. The body registry uses three dense indices. -/
def registry : Abstract.Registry Tag (Fin 3) where
  label i := if i.val = 0 then .fault else if i.val = 1 then .aligned else .split
  id t := match t with
    | .fault => 0
    | .aligned => 1
    | .split => 2
  lookup := by intro t; cases t <;> rfl

def plan := program.number registry

def memory (m : Nat → Word) : Service Input Request (Option Word) :=
  fun _ ops => Offline.check m ops m

/-- Each honest load uses one boot and one body visit. Capacity one per ID
    suffices regardless of address, cost, contents or outcome. -/
private theorem fitsOne (m : Nat → Word) (q : Claim Input (Option Word)) :
    sourceBound plan (policy m) (registry.planner planner) 1 q := by
  intro xs path _
  obtain ⟨e,rfl⟩ := List.length_eq_one_iff.mp (one_edge path)
  refine ⟨Nat.le_refl _, fun tag => ?_⟩
  simp [paint, Bus.stamp, List.count_cons]
  split <;> decide

/-- No assumptions about honest advice, tag selection, ordering or capacities.
    The full gas charge and address have already been computed at this boundary. -/
theorem accepts_iff (m : Nat → Word) (q : Claim Input (Option Word)) :
    linked plan (memory m) 1 q ↔ q.output = expected m q.input := by
  have compiler := toPermCS plan (Projection.project plan) (policy m) (registry.planner planner)
    (registry.soundAt (p := program) program_safe)
    (registry.covers (p := program) program_covers)
    (fun _ => trivial) (memory m) (fun _ es => MemoryBus.sparse m es m) 1
  rw [← load_iff m q]
  exact ⟨compiler.sound q, fun h => compiler.complete q h (fitsOne m q)⟩

end Load
end ZkEvm.Integration
