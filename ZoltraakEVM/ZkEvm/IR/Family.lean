import ZkEvm.IR.Control

/-! Build a finite product of disjoint channels from the names actually used
by the trace. The high contract quantifies over all names. -/
set_option autoImplicit false
namespace ZkEvm.IR

structure Bundle where
  Token : Type
  body : IR3 Token

def Bundle.ok (p : Bundle) := holds p.body

def Bundle.pair (a b : Bundle) : Bundle := ⟨_,.both a.body b.body⟩

def product {I T : Type} (leaf : I → IR3 T) : List I → Bundle
  | [] => ⟨_, .ram () []⟩
  | i :: is => Bundle.pair ⟨_,leaf i⟩ (product leaf is)

theorem product_iff {I T : Type} (leaf : I → IR3 T) (is : List I) :
    (product leaf is).ok ↔ ∀ i ∈ is, holds (leaf i) := by
  induction is with
  | nil => exact ⟨fun _ _ h => (nomatch h), fun _ => ⟨_,.nil _⟩⟩
  | cons i is ih =>
    change holds (leaf i) ∧ (product leaf is).ok ↔ _
    rw [ih,List.forall_mem_cons]

variable {I A T : Type} [DecidableEq I]

def project (i : I) (es : List (I × A)) : List A :=
  es.filterMap fun (j,a) => if i = j then some a else none

def family (leaf : List A → IR3 T) (es : List (I × A)) : Bundle :=
  product (fun i => leaf (project i es)) (es.map Prod.fst).eraseDups

theorem family_iff (leaf : List A → IR3 T) (init : holds (leaf [])) (es : List (I × A)) :
    (family leaf es).ok ↔ ∀ i, holds (leaf (project i es)) := by
  rw [family,product_iff]
  constructor
  · intro h i
    by_cases hit : i ∈ es.map Prod.fst
    · exact h i (by simpa using hit)
    have idle : project i es = [] := by
      clear h
      induction es with
      | nil => rfl
      | cons e es ih =>
        rcases e with ⟨j,a⟩
        simp only [List.map_cons,List.mem_cons,not_or] at hit
        simpa [project,hit.1] using ih hit.2
    rw [idle]
    exact init
  · exact fun h i _ => h i

end ZkEvm.IR
