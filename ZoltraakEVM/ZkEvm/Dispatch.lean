import ZkEvm.Core

/-! One semantic component may have multiple physical implementations.
    The selected tag describes this step. The predecessor only forwards it. -/
set_option autoImplicit false
namespace ZkEvm.Dispatch

inductive Next (S R : Type) where
  | go (state : S)
  | halt (result : R)
  deriving Repr, DecidableEq

structure Edge (S E R : Type) where
  src : S
  events : List E
  dst : Next S R
  deriving Repr, DecidableEq

variable {S E R L Tag : Type}

def flow (legal : Edge S E R → Prop) : Step (Next S R) (Edge S E R) :=
  fun a e b => a = .go e.src ∧ legal e ∧ b = e.dst

structure Visit (S E R L Tag : Type) where
  edge : Edge S E R
  before : L
  tag : Tag
  after : L
  deriving Repr, DecidableEq

structure Variants (S E R L Tag : Type) where
  family : S → Nat
  owner : Tag → Nat
  guard : Visit S E R L Tag → Prop

def Variants.check (v : Variants S E R L Tag) (r : Visit S E R L Tag) : Prop :=
  v.owner r.tag = v.family r.edge.src ∧ v.guard r

/-- The planner does not appear in this relation. -/
def selected (v : Variants S E R L Tag) :
    Step (Next S R × L) (Visit S E R L Tag) :=
  fun a r b => a = (.go r.edge.src, r.before) ∧ v.check r ∧ b = (r.edge.dst, r.after)

/-- Soundness for arbitrary prover-selected conformations. -/
def Safe (legal : Edge S E R → Prop) (v : Variants S E R L Tag) : Prop :=
  ∀ r, v.check r → legal r.edge

/-- An honest planner gets only the entry layout and one completed component.
    It can use the observed reads and the outcome. It cannot inspect the suffix. -/
structure Planner (S E R L Tag : Type) where
  ok : L → Next S R → Prop
  pick : L → Edge S E R → Tag × L

def Covers (legal : Edge S E R → Prop) (v : Variants S E R L Tag)
    (p : Planner S E R L Tag) : Prop :=
  ∀ l e, p.ok l (.go e.src) → legal e →
    v.check ⟨e, l, (p.pick l e).1, (p.pick l e).2⟩ ∧ p.ok (p.pick l e).2 e.dst

def paint (p : Planner S E R L Tag) (l : L) :
    List (Edge S E R) → List (Visit S E R L Tag)
  | [] => []
  | e :: es =>
    let (tag, next) := p.pick l e
    ⟨e, l, tag, next⟩ :: paint p next es

@[simp] theorem erase_paint (p : Planner S E R L Tag) (l : L) (xs : List (Edge S E R)) :
    (paint p l xs).map Visit.edge = xs := by
  induction xs generalizing l with
  | nil => rfl
  | cons e es ih => simp [paint, ih]

variable {legal : Edge S E R → Prop} {v : Variants S E R L Tag}
  {p : Planner S E R L Tag}

/-- Arbitrary accepted choices erase to the same ordered effects and exit. -/
theorem erase (safe : Safe legal v) {a b rs} (h : Run (selected v) a rs b) :
    Run (flow legal) a.1 (rs.map Visit.edge) b.1 := by
  induction h with
  | nil => exact .nil _
  | cons first _ ih =>
    exact Run.cons ⟨congrArg Prod.fst first.1, safe _ first.2.1,
      congrArg Prod.fst first.2.2⟩ ih

/-- Coverage includes every reachable entry layout, so local choices compose. -/
theorem decorate (cover : Covers legal v p) {a b xs l}
    (h : Run (flow legal) a xs b) (start : p.ok l a) :
    ∃ u, Run (selected v) (a, l) (paint p l xs) (b, u) ∧ p.ok u b := by
  induction h generalizing l with
  | nil => exact ⟨_, .nil _, start⟩
  | @cons s e t es u first _ ih =>
    obtain ⟨rfl, ok, rfl⟩ := first
    obtain ⟨pass, next⟩ := cover l e start ok
    obtain ⟨last, run, terminal⟩ := ih next
    exact ⟨last, Run.cons ⟨rfl, pass, rfl⟩ run, terminal⟩

end ZkEvm.Dispatch
