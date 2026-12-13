import ZkEvm.Deterministic

/-! Adaptive queries to an immutable prestate. Mutable reads are computed
from prior writes and rollback state, or must include a version in the query.
An opening's evidence names the finite set of hash inputs it used. -/
set_option autoImplicit false
namespace ZkEvm.ReadAgreement
open Script

variable {Q : Type} {A : Q → Type} {R Root Input Digest : Type}

/-- Agreement only at keys requested by both executions. -/
def Agree (xs ys : List (Sigma A)) : Prop :=
  ∀ (q : Q) (a b : A q), ⟨q,a⟩ ∈ xs → ⟨q,b⟩ ∈ ys → a = b

/-- The next query is determined by the preceding replies. Agreement on the
intersection therefore implies identical transcripts, even with branching. -/
theorem given_reads {p : Code A R} {r s xs ys} (left : Local p r xs) (right : Local p s ys)
    (same : Agree xs ys) : r = s ∧ xs = ys := by
  induction left generalizing s ys with
  | pure => cases right; exact ⟨rfl,rfl⟩
  | @ask q k a r tail _ ih =>
    cases right with
    | @ask _ _ b _ rest run =>
      have eq := same q a b (.head _) (.head _)
      subst b
      obtain ⟨rfl,rfl⟩ := ih run fun i x y hx hy =>
        same i x y (.tail _ hx) (.tail _ hy)
      exact ⟨rfl,rfl⟩

def Collision (hash : Input → Digest) (used : List Input) : Prop :=
  ∃ x ∈ used, ∃ y ∈ used, x ≠ y ∧ hash x = hash y

/-- Separate proof obligation for the authenticated data structure. It
covers absence as well as membership. No global injectivity is assumed. -/
def Binding (hash : Input → Digest)
    (opens : Root → List Input → (q : Q) → A q → Prop) : Prop :=
  ∀ root l r q a b, opens root l q a → opens root r q b →
    a = b ∨ Collision hash (l ++ r)

def Checked (opens : Root → List Input → (q : Q) → A q → Prop)
    (root : Root) (used : List Input) (xs : List (Sigma A)) : Prop :=
  ∀ q a, ⟨q,a⟩ ∈ xs → opens root used q a

/-- Applies to any execution semantics that satisfies the read-agreement
law. The two witnesses may use different paths and private evidence. -/
theorem collision_or_determinism {hash : Input → Digest}
    {opens : Root → List Input → (q : Q) → A q → Prop}
    (binding : Binding hash opens) {root l r xs ys} {a b : R}
    (determined : Agree xs ys → a = b)
    (left : Checked opens root l xs) (right : Checked opens root r ys) :
    Collision hash (l ++ r) ∨ a = b := by
  by_cases hit : Collision hash (l ++ r)
  · exact .inl hit
  apply Or.inr
  apply determined
  intro q x y hx hy
  exact (binding root l r q x y (left q x hx) (right q y hy)).resolve_right hit

theorem script {hash : Input → Digest}
    {opens : Root → List Input → (q : Q) → A q → Prop}
    (binding : Binding hash opens) {root l r xs ys} {p : Code A R} {a b : R}
    (run₁ : Local p a xs) (run₂ : Local p b ys)
    (left : Checked opens root l xs) (right : Checked opens root r ys) :
    Collision hash (l ++ r) ∨ (a,xs) = (b,ys) :=
  collision_or_determinism binding
    (fun same => Prod.ext (given_reads run₁ run₂ same).1 (given_reads run₁ run₂ same).2) left right

end ZkEvm.ReadAgreement
