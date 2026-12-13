import Integration.Projection
import ZkEvm.TLoadRows
import ZkEvm.Cost

/-! The message theorem uses all resource projections. The TLOAD application
    starts at an interior cut, so it uses the online relation between two
    service states, without reinitializing the stack or opening a root scope. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open Dispatch Evm Machine

section Gas
variable {S E R L : Type} {n : Nat}

/-- Convert the amortized price proof to the exact per-component premise of
    toPermCS. Used for the selected witness, with a separate boot slot. -/
theorem fromGas (p : Plan S E R L n) (a : Policy S E R)
    (planner : Planner S E R L (Fin n)) (m : Cost.Model S E R L (Fin n))
    (pays : Cost.Pays m a.legal planner) (cover : Covers a.legal p.variants planner)
    (init : ∀ i, planner.ok p.layout (.go i)) (positive : ∀ tag, 1 ≤ m.price tag)
    (q : Claim S R) (gas : Nat) (budget : ∀ xs,
      Run (flow a.legal) (.go q.input) xs (.halt q.output) →
      a.service q (xs.flatMap Edge.events) → (xs.map m.gross).sum ≤ gas) :
    sourceBound p a planner (max 1 (m.rate * gas + m.potential (.go q.input) p.layout)) q :=
  fun xs path ok => Cost.capacity m pays cover positive path (init _) (budget xs path ok)

end Gas

section Message
variable {S R K X B L F : Type} {n : Nat} [DecidableEq K]

/-- One local reference simulation and one receipt proof per installed tag.
    Backend substitution takes only the independent resource laws. -/
theorem message (b : Machine.Boundary S R B) (other : Step B X)
    (p : Plan S (Wire K X) R L n) (legal : Edge S (Wire K X) R → Prop)
    (ref : Reference.Model S R F) (rel : F → Next S R × State K B → Prop)
    (opcodes : Reference.Local (manager b other) legal ref rel)
    (planner : Planner S (Wire K X) R L (Fin n))
    (each : ∀ tag, p.soundAt legal tag) (cover : Covers legal p.variants planner)
    (init : ∀ s, planner.ok p.layout (.go s))
    (c : Checks S R K X) (ok : Agrees (logical b other) c) (bound : Nat) :
    Bounded ref.accepts (linked p (check b.why c) bound)
      (sourceBound p ⟨legal, (manager b other).service⟩ planner bound) :=
  Exact.thenBounded (Reference.agreement _ _ opcodes)
    (toPermCS p (Projection.project p) _ planner each cover init
      (check b.why c) (Machine.replace b other ok) bound)

end Message

section TLoad
open Evm.TLoad
variable {S R K X B : Type} [DecidableEq K]
    (b : Machine.Boundary S R B) (other : Step B X) (s t : State K B)

/-- One boot and one opcode row. A successful transition is equality of the
    entire post-state, including the untouched services and suspended callers. -/
theorem tload_iff (q : Claim Input Outcome) (live : q.input.site.frame = s.1.active)
    (bound : (s.2.1 q.input.site.frame).length ≤ 1024) :
    linked program (fragment b other s t).service 1 q ↔
      (q.output,t) = expected q.input.site s q.input.gas := by
  let a := fragment b other s t
  have compiler := toPermCS program (Projection.project program) a plan each cover
    (fun _ => trivial) a.service (fun _ _ => Iff.rfl) 1
  rw [← source_iff b other s t q live bound]
  refine ⟨compiler.sound q, fun h => compiler.complete q h ?_⟩
  intro xs path _
  obtain ⟨e,rfl⟩ := List.length_eq_one_iff.mp (once path)
  refine ⟨Nat.le_refl _, fun tag => ?_⟩
  simp [paint, Bus.stamp, List.count_cons]
  split <;> decide

end TLoad

end ZkEvm.Integration
