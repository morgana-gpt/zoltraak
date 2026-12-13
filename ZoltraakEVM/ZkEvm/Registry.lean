import ZkEvm.Components

/-! Injective numbering of abstract components. Multiple physical IDs may
    implement one tag. Every accepted ID is checked using the tag it denotes. -/
set_option autoImplicit false
namespace ZkEvm.Abstract

open Dispatch
variable {S E R L T I : Type}

structure Registry (T I : Type) where
  label : I → T
  id : T → I
  lookup : ∀ t, label (id t) = t

def Program.number (p : Program S E R L T) (r : Registry T I) : Program S E R L I where
  family := p.family
  layout := p.layout
  component i := p.component (r.label i)

def Registry.planner (r : Registry T I) (h : Planner S E R L T) : Planner S E R L I where
  ok := h.ok
  pick l e := (r.id (h.pick l e).1, (h.pick l e).2)

theorem Registry.soundAt (r : Registry T I) {p : Program S E R L T}
    {legal : Edge S E R → Prop} (safe : Safe legal p.variants) (i : I) :
    (p.number r).soundAt legal i := by
  intro a family ok
  exact safe ⟨⟨a.input,List.ofFn a.effects,a.output⟩,a.before,r.label i,a.after⟩
    ⟨family, a.effects, rfl, ok⟩

theorem Registry.covers (r : Registry T I) {p : Program S E R L T}
    {legal : Edge S E R → Prop} {h : Planner S E R L T}
    (cover : Covers legal p.variants h) :
    Covers legal (p.number r).variants (r.planner h) := by
  intro l e start ok
  obtain ⟨check, next⟩ := cover l e start ok
  refine ⟨?_,next⟩
  simpa only [Variants.check, Program.variants, Program.number, planner, r.lookup] using check

end ZkEvm.Abstract
