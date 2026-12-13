import ZkEvm.Bus
import ZkEvm.Pipeline

/-! Capacity for the honest EVM witness. Prices count work in a chosen unit.
    Gas measures consumption before refunds, excluding transfers between frames.
    The application justifies that accounting against its fork's gas limit. -/
set_option autoImplicit false
namespace ZkEvm.Cost
open Dispatch

structure Model (S E R L Tag : Type) where
  price : Tag → Nat
  extra : Visit S E R L Tag → Nat
  gross : Edge S E R → Nat
  potential : Next S R → L → Nat
  rate : Nat

variable {S E R L Tag : Type} (m : Model S E R L Tag)

def charge (r : Visit S E R L Tag) : Nat := m.price r.tag + m.extra r

/-- A local obligation for the planned variant of a legal opcode or helper.
    A zero-gas step can spend credit reserved by earlier steps. -/
def Pays (legal : Edge S E R → Prop) (p : Planner S E R L Tag) : Prop :=
  ∀ l e, p.ok l (.go e.src) → legal e →
    let choice := p.pick l e
    charge m ⟨e,l,choice.1,choice.2⟩ + m.potential e.dst choice.2 ≤
      m.rate * m.gross e + m.potential (.go e.src) l

variable {legal : Edge S E R → Prop} {v : Variants S E R L Tag}
    {p : Planner S E R L Tag} {a b : Next S R} {l : L} {xs : List (Edge S E R)}

private theorem combine {x y a b c g h : Nat} (head : x + b ≤ g + a)
    (tail : y + c ≤ h + b) : x + y + c ≤ g + h + a := by omega

/-- The bound and the accepted selection concern the same painted path. -/
theorem telescope (pays : Pays m legal p) (cover : Covers legal v p)
    (path : Run (flow legal) a xs b) (start : p.ok l a) :
    ∃ u, Run (selected v) (a,l) (paint p l xs) (b,u) ∧
      ((paint p l xs).map (charge m)).sum + m.potential b u ≤
        m.rate * (xs.map m.gross).sum + m.potential a l := by
  induction path generalizing l with
  | nil => exact ⟨l, .nil _, by simp [paint]⟩
  | @cons _ e _ _ _ first _ ih =>
    obtain ⟨rfl, ok, rfl⟩ := first
    obtain ⟨pass, next⟩ := cover l e start ok
    obtain ⟨u, run, tail⟩ := ih next
    refine ⟨u, Run.cons ⟨rfl, pass, rfl⟩ run, ?_⟩
    simp only [paint, List.map_cons, List.sum_cons, Nat.mul_add]
    exact combine (pays l e start ok) tail

/-- A single bucket's contribution to the weighted sum. -/
theorem bucket [DecidableEq Tag] (rs : List (Visit S E R L Tag)) (tag : Tag) :
    (rs.map Visit.tag).count tag * m.price tag ≤ (rs.map (charge m)).sum := by
  induction rs with
  | nil => simp
  | cons r rs ih =>
    simp only [List.map_cons, List.sum_cons, List.count_cons, Nat.add_mul]
    by_cases eq : r.tag = tag
    · subst tag
      simp only [beq_self_eq_true, ↓reduceIte, Nat.one_mul]
      unfold charge at *
      omega
    · simp [eq]
      omega

/-- One boot row and the honest number of visits of each physical tag fit
    within the same per-component bound used by the PermCS adapter. -/
theorem capacity [DecidableEq Tag] {gas : Nat} (pays : Pays m legal p)
    (cover : Covers legal v p) (positive : ∀ tag, 1 ≤ m.price tag)
    (path : Run (flow legal) a xs b) (start : p.ok l a)
    (budget : (xs.map m.gross).sum ≤ gas) :
    1 ≤ max 1 (m.rate * gas + m.potential a l) ∧
    ∀ tag, ((Bus.stamp 0 0 (paint p l xs)).map (fun w => w.visit.tag)).count tag ≤
      max 1 (m.rate * gas + m.potential a l) := by
  obtain ⟨_, _, cost⟩ := telescope m pays cover path start
  refine ⟨by omega, fun tag => ?_⟩
  have tags := congrArg (List.map Visit.tag) (Bus.unstamp (paint p l xs) 0 0)
  rw [List.map_map] at tags
  rw [show (fun w : Bus.Row S E R L Tag => w.visit.tag) = Visit.tag ∘ Bus.Row.visit from rfl, tags]
  have spent := Nat.mul_le_mul_left m.rate budget
  have one := Nat.mul_le_mul_left ((paint p l xs).map Visit.tag |>.count tag) (positive tag)
  rw [Nat.mul_one] at one
  have rows := bucket m (paint p l xs) tag
  omega

end ZkEvm.Cost
