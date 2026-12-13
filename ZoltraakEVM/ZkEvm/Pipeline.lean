import ZkEvm.Context
import ZkEvm.Dispatch

/-! The component proof and the service proof meet on an ordered event list.
    Hiding the event list too early would allow implementations to change read replies. -/
set_option autoImplicit false
namespace ZkEvm
open Dispatch

structure Claim (S R : Type) where
  input : S
  output : R

abbrev Service (S E R : Type) := Claim S R → List E → Prop

variable {S E R L Tag K W : Type}

structure Policy (S E R : Type) where
  legal : Edge S E R → Prop
  service : Service S E R

def source (a : Policy S E R) (q : Claim S R) : Prop :=
  ∃ xs, Run (flow a.legal) (.go q.input) xs (.halt q.output) ∧
    a.service q (xs.flatMap Edge.events)

/-- The selected RCS has a single sequential effectful spine. Pure side calls
    can be verified within a row certificate. Calls into the EVM change context. -/
def rcs (v : Variants S E R L Tag) (l : L) (svc : Service S E R)
    (q : Claim S R) : Prop :=
  ∃ rs u, Run (selected v) (.go q.input, l) rs (.halt q.output, u) ∧
    svc q ((rs.map Visit.edge).flatMap Edge.events)

theorem selectExact (a : Policy S E R) (v : Variants S E R L Tag) (l : L)
    (p : Planner S E R L Tag) (safe : Safe a.legal v) (cover : Covers a.legal v p)
    (start : ∀ s, p.ok l (.go s)) :
    Exact (source a) (rcs v l a.service) := by
  constructor
  · rintro q ⟨rs, _, steps, ok⟩
    exact ⟨rs.map Visit.edge, erase safe steps, ok⟩
  · rintro q ⟨xs, steps, ok⟩
    obtain ⟨u, path, _⟩ := decorate cover steps (start q.input)
    refine ⟨paint p l xs, u, path, ?_⟩
    rw [erase_paint]
    exact ok

theorem swapService (v : Variants S E R L Tag) (l : L) {a b : Service S E R}
    (same : ∀ q es, a q es ↔ b q es) : Exact (rcs v l a) (rcs v l b) := by
  constructor
  · rintro q ⟨rs, u, run, ok⟩
    exact ⟨rs, u, run, (same q _).mpr ok⟩
  · rintro q ⟨rs, u, run, ok⟩
    exact ⟨rs, u, run, (same q _).mp ok⟩

namespace Context

/-- Services are checked on exactly the events for this statement. The root
    output carries the committed status. The application binds its final state
    and any read-only baseline, logs and public outputs to the statement. -/
structure Boundary (S R W : Type) where
  limit : Nat
  initial : Claim S R → W
  outcome : R → Exit
  final : Claim S R → W → Prop

def services [DecidableEq K] (b : Boundary S R W) (base : Step W E) :
    Service S (Event K E) R :=
  fun q es => validControl b.limit es ∧
    ∃ w, Scope.accepts base (b.initial q) (bracket es (b.outcome q.output)) w ∧ b.final q w

/-- Make the caller independent of both physical managers. The second leg
    may use an offline journal, authenticated tree or checkpointed RAM. -/
def link (control : List (Event K E) → Prop)
    (memory : Claim S R → List (Scope.Cmd E) → Prop) (outcome : R → Exit) :
    Service S (Event K E) R :=
  fun q es => control es ∧ memory q (bracket es (outcome q.output))

theorem linkCorrect [DecidableEq K] (b : Boundary S R W) (base : Step W E)
    (control : List (Event K E) → Prop) (memory : Claim S R → List (Scope.Cmd E) → Prop)
    (hc : ∀ es, validControl b.limit es ↔ control es)
    (hm : ∀ q ops, (∃ w, Scope.accepts base (b.initial q) ops w ∧ b.final q w) ↔ memory q ops)
    (q : Claim S R) (es : List (Event K E)) :
    services b base q es ↔ link control memory b.outcome q es :=
  and_congr (hc es) (hm q _)
end Context

/-- The external semantics may be a pinned executable Lean model with a
    termination hypothesis in its relational graph. -/
def ReferenceAgreement (ref : Contract (Claim S R)) (a : Policy S E R) : Prop :=
  Exact ref (source a)

theorem endToEnd {ref : Contract (Claim S R)} (a : Policy S E R)
    (v : Variants S E R L Tag) (l : L) (p : Planner S E R L Tag)
    (agree : ReferenceAgreement ref a) (safe : Safe a.legal v)
    (cover : Covers a.legal v p) (start : ∀ s, p.ok l (.go s))
    {svc : Service S E R} (replace : ∀ q es, a.service q es ↔ svc q es)
    {target fits : Contract (Claim S R)}
    (backend : Bounded (rcs v l svc) target fits) : Bounded ref target fits :=
  Exact.thenBounded (Exact.trans (Exact.trans agree (selectExact a v l p safe cover start))
    (swapService v l replace)) backend

end ZkEvm
