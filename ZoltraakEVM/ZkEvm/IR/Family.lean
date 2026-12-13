import ZkEvm.IR.Control

/-! Build a finite product of disjoint channels from the names actually used
by the trace. The high contract quantifies over all names. -/
set_option autoImplicit false
namespace ZkEvm.IR

structure Bundle where
  Token : Type
  body : IR3 Token

def Bundle.ok (bundle : Bundle) := holds bundle.body

def Bundle.pair (left right : Bundle) : Bundle := ⟨_, .both left.body right.body⟩

def product {ResourceId TokenType : Type} (leaf : ResourceId → IR3 TokenType) : List ResourceId → Bundle
  | [] => ⟨_, .ram () []⟩
  | resourceId :: resourceIds => Bundle.pair ⟨_, leaf resourceId⟩ (product leaf resourceIds)

theorem product_iff {ResourceId TokenType : Type} (leaf : ResourceId → IR3 TokenType) (resourceIds : List ResourceId) :
    (product leaf resourceIds).ok ↔ ∀ resourceId ∈ resourceIds, holds (leaf resourceId) := by
  induction resourceIds with
  | nil => exact ⟨fun _ _ membership => (nomatch membership), fun _ => ⟨_, .nil _⟩⟩
  | cons resourceId resourceIds inductionHypothesis =>
    change holds (leaf resourceId) ∧ (product leaf resourceIds).ok ↔ _
    rw [inductionHypothesis, List.forall_mem_cons]

variable {ResourceId Operation TokenType : Type} [DecidableEq ResourceId]

def project (resourceId : ResourceId) (operations : List (ResourceId × Operation)) : List Operation :=
  operations.filterMap fun (ownerId, operation) => if resourceId = ownerId then some operation else none

def family (leaf : List Operation → IR3 TokenType) (operations : List (ResourceId × Operation)) : Bundle :=
  product (fun resourceId => leaf (project resourceId operations)) (operations.map Prod.fst).eraseDups

theorem family_iff (leaf : List Operation → IR3 TokenType) (init : holds (leaf [])) (operations : List (ResourceId × Operation)) :
    (family leaf operations).ok ↔ ∀ resourceId, holds (leaf (project resourceId operations)) := by
  rw [family, product_iff]
  constructor
  · intro allValid resourceId
    by_cases hit : resourceId ∈ operations.map Prod.fst
    · exact allValid resourceId (by simpa using hit)
    have idle : project resourceId operations = [] := by
      clear allValid
      induction operations with
      | nil => rfl
      | cons entry operations inductionHypothesis =>
        rcases entry with ⟨ownerId, operation⟩
        simp only [List.map_cons, List.mem_cons, not_or] at hit
        simpa [project, hit.1] using inductionHypothesis hit.2
    rw [idle]
    exact init
  · exact fun allValid resourceId _ => allValid resourceId

end ZkEvm.IR
