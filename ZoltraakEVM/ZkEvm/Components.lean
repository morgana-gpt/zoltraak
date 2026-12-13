import ZkEvm.Pipeline

/-! Public API for an abstract component. Each occurrence has one control
    input, one continuation or result, and a fixed number of ordered effects.
    A relation may existentially quantify its own private data. -/
set_option autoImplicit false
namespace ZkEvm.Abstract
open Dispatch

structure Ports (S E R L : Type) (count : Nat) where
  input : S
  before : L
  effects : Fin count → E
  output : Next S R
  after : L

structure Component (S E R L : Type) where
  family : Nat
  count : Nat
  relation : Ports S E R L count → Prop

/-- The application chooses an abstract tag type. Only the final adapter
    uses a numbered component registry. -/
structure Program (S E R L Tag : Type) where
  family : S → Nat
  layout : L
  component : Tag → Component S E R L

variable {S E R L Tag : Type}

def Component.holds (c : Component S E R L) (e : Edge S E R) (l l' : L) : Prop :=
  ∃ xs : Fin c.count → E, e.events = List.ofFn xs ∧ c.relation ⟨e.src,l,xs,e.dst,l'⟩

def Program.variants (p : Program S E R L Tag) : Variants S E R L Tag where
  family := p.family
  owner tag := (p.component tag).family
  guard w := (p.component w.tag).holds w.edge w.before w.after

theorem Program.arity (p : Program S E R L Tag) (r : Visit S E R L Tag)
    (h : p.variants.check r) : r.edge.events.length = (p.component r.tag).count := by
  obtain ⟨xs, eq, _⟩ := h.2
  rw [eq, List.length_ofFn]

def Program.accepts (p : Program S E R L Tag) (svc : Service S E R) :=
  rcs p.variants p.layout svc

/-- Each tag discharges a local implication. This target never mentions
    the planner, the checkpoint implementation or a particular caller. -/
def Program.soundAt (p : Program S E R L Tag) (legal : Edge S E R → Prop) (tag : Tag) : Prop :=
  ∀ (a : Ports S E R L (p.component tag).count),
    (p.component tag).family = p.family a.input →
    (p.component tag).relation a → legal ⟨a.input, List.ofFn a.effects, a.output⟩

theorem Program.safe (p : Program S E R L Tag) (legal : Edge S E R → Prop)
    (each : ∀ tag, p.soundAt legal tag) : Safe legal p.variants := by
  rintro ⟨⟨s, es, out⟩, l, tag, l'⟩ ⟨family, xs, same, check⟩
  change es = List.ofFn xs at same
  change legal ⟨s, es, out⟩
  rw [same]
  exact each tag ⟨s,l,xs,out,l'⟩ family check

/-- Define a component by a predicate on lists and prove its arity separately.
    This avoids casts and Fin arithmetic in proofs about the predicate. -/
def bundle (v : Variants S E R L Tag) (layout : L) (size : Tag → Nat) :
    Program S E R L Tag where
  family := v.family
  layout := layout
  component tag := {
    family := v.owner tag
    count := size tag
    relation := fun a =>
      v.guard ⟨⟨a.input, List.ofFn a.effects, a.output⟩, a.before, tag, a.after⟩
  }

private theorem enumerate (xs : List E) (n : Nat) (h : xs.length = n) :
    ∃ f : Fin n → E, xs = List.ofFn f := by
  subst n
  exact ⟨fun i => xs[i.val], List.ofFn_getElem.symm⟩

theorem bundle_check (v : Variants S E R L Tag) (layout : L) (size : Tag → Nat)
    (arity : ∀ r, v.check r → r.edge.events.length = size r.tag)
    (r : Visit S E R L Tag) :
    (bundle v layout size).variants.check r ↔ v.check r := by
  rcases r with ⟨⟨s, es, out⟩, l, t, u⟩
  change (v.owner t = v.family s ∧ ∃ f : Fin (size t) → E, es = List.ofFn f ∧
    v.guard ⟨⟨s,List.ofFn f,out⟩,l,t,u⟩) ↔ v.check ⟨⟨s,es,out⟩,l,t,u⟩
  constructor
  · rintro ⟨family, f, rfl, guard⟩
    exact ⟨family, guard⟩
  · intro h
    obtain ⟨f, rfl⟩ := enumerate es (size t) (arity _ h)
    exact ⟨h.1, f, rfl, h.2⟩

end ZkEvm.Abstract
