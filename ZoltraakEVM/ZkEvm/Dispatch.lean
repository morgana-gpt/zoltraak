import ZkEvm.Core

/-! One semantic component may have multiple physical implementations.
    The selected tag describes this step. The predecessor only forwards it. -/
set_option autoImplicit false
namespace ZkEvm.Dispatch

inductive Next (State Result : Type) where
  | go (state : State)
  | halt (result : Result)
  deriving Repr, DecidableEq

structure Edge (State Effect Result : Type) where
  src : State
  events : List Effect
  dst : Next State Result
  deriving Repr, DecidableEq

variable {State Effect Result Layout Tag : Type}

def flow (legal : Edge State Effect Result → Prop) : Step (Next State Result) (Edge State Effect Result) :=
  fun before edge after => before = .go edge.src ∧ legal edge ∧ after = edge.dst

structure Visit (State Effect Result Layout Tag : Type) where
  edge : Edge State Effect Result
  before : Layout
  tag : Tag
  after : Layout
  deriving Repr, DecidableEq

structure Variants (State Effect Result Layout Tag : Type) where
  family : State → Nat
  owner : Tag → Nat
  guard : Visit State Effect Result Layout Tag → Prop

def Variants.check (variants : Variants State Effect Result Layout Tag) (visit : Visit State Effect Result Layout Tag) : Prop :=
  variants.owner visit.tag = variants.family visit.edge.src ∧ variants.guard visit

/-- The planner does not appear in this relation. -/
def selected (variants : Variants State Effect Result Layout Tag) :
    Step (Next State Result × Layout) (Visit State Effect Result Layout Tag) :=
  fun before visit after => before = (.go visit.edge.src, visit.before) ∧ variants.check visit ∧ after = (visit.edge.dst, visit.after)

/-- Soundness for arbitrary prover-selected conformations. -/
def Safe (legal : Edge State Effect Result → Prop) (variants : Variants State Effect Result Layout Tag) : Prop :=
  ∀ visit, variants.check visit → legal visit.edge

/-- An honest planner gets only the entry layout and one completed component.
    It can use the observed reads and the outcome. It cannot inspect the suffix. -/
structure Planner (State Effect Result Layout Tag : Type) where
  ok : Layout → Next State Result → Prop
  pick : Layout → Edge State Effect Result → Tag × Layout

def Covers (legal : Edge State Effect Result → Prop) (variants : Variants State Effect Result Layout Tag)
    (planner : Planner State Effect Result Layout Tag) : Prop :=
  ∀ layout edge, planner.ok layout (.go edge.src) → legal edge →
    variants.check ⟨edge, layout, (planner.pick layout edge).1, (planner.pick layout edge).2⟩ ∧ planner.ok (planner.pick layout edge).2 edge.dst

def paint (planner : Planner State Effect Result Layout Tag) (layout : Layout) :
    List (Edge State Effect Result) → List (Visit State Effect Result Layout Tag)
  | [] => []
  | edge :: remainingEdges =>
    let (tag, nextLayout) := planner.pick layout edge
    ⟨edge, layout, tag, nextLayout⟩ :: paint planner nextLayout remainingEdges

@[simp] theorem erase_paint (planner : Planner State Effect Result Layout Tag) (layout : Layout) (edges : List (Edge State Effect Result)) :
    (paint planner layout edges).map Visit.edge = edges := by
  induction edges generalizing layout with
  | nil => rfl
  | cons edge remainingEdges inductionHypothesis => simp [paint, inductionHypothesis]

variable {legal : Edge State Effect Result → Prop} {variants : Variants State Effect Result Layout Tag}
  {planner : Planner State Effect Result Layout Tag}

/-- Arbitrary accepted choices erase to the same ordered effects and exit. -/
theorem erase (safe : Safe legal variants) {before after visits} (execution : Run (selected variants) before visits after) :
    Run (flow legal) before.1 (visits.map Visit.edge) after.1 := by
  induction execution with
  | nil => exact .nil _
  | cons first _ inductionHypothesis =>
    exact Run.cons ⟨congrArg Prod.fst first.1, safe _ first.2.1,
      congrArg Prod.fst first.2.2⟩ inductionHypothesis

/-- Coverage includes every reachable entry layout, so local choices compose. -/
theorem decorate (cover : Covers legal variants planner) {before after edges layout}
    (execution : Run (flow legal) before edges after) (start : planner.ok layout before) :
    ∃ finalLayout, Run (selected variants) (before, layout) (paint planner layout edges) (after, finalLayout) ∧ planner.ok finalLayout after := by
  induction execution generalizing layout with
  | nil => exact ⟨_, .nil _, start⟩
  | @cons initialState edge nextState remainingEdges finalState first _ inductionHypothesis =>
    obtain ⟨rfl, ok, rfl⟩ := first
    obtain ⟨pass, next⟩ := cover layout edge start ok
    obtain ⟨last, run, terminal⟩ := inductionHypothesis next
    exact ⟨last, Run.cons ⟨rfl, pass, rfl⟩ run, terminal⟩

end ZkEvm.Dispatch
