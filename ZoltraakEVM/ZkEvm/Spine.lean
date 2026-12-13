import ZkEvm.Dispatch

/-! A projected control bus has one root, one receipt per effectful visit,
    and zero or one continuation per visit. Strict progress rules out junk.
    Multiplicity is preserved even if the row type has no decidable equality. -/
set_option autoImplicit false
namespace ZkEvm.Spine
open Dispatch

variable {A B W : Type}

def outs : Next A B → List A
  | .go a => [a]
  | .halt _ => []

structure Ports (W A B : Type) where
  src : W → A
  dst : W → Next A B
  rank : A → Nat
  progress : ∀ w a, dst w = .go a → rank (src w) < rank a

variable (p : Ports W A B)

def edge : Step (Next A B) W := fun a w b => a = .go (p.src w) ∧ b = p.dst w

def balanced (root : A) (ws : List W) : Prop :=
  (root :: ws.flatMap (fun w => outs (p.dst w))).Perm (ws.map p.src)

theorem perm_flat {U : Type} {xs ys : List W} (h : xs.Perm ys) (f : W → List U) :
    (xs.flatMap f).Perm (ys.flatMap f) := by
  induction h with
  | nil => exact .nil
  | cons a _ ih => exact ih.append_left (f a)
  | swap a b xs =>
    simp only [List.flatMap_cons, ← List.append_assoc]
    exact List.perm_append_comm.append_right _
  | trans _ _ i j => exact i.trans j

/-- No nonempty balanced control suffix can float free of a root. -/
theorem no_junk {ws : List W}
    (h : (ws.flatMap fun w => outs (p.dst w)).Perm (ws.map p.src)) :
    ws = [] := by
  have absent : ∀ n, ∀ w ∈ ws, p.rank (p.src w) < n → False := by
    intro n
    induction n with
    | zero => intros; omega
    | succ n ih =>
      intro w hw lt
      have mem := h.mem_iff.mpr (List.mem_map.mpr ⟨w, hw, rfl⟩)
      obtain ⟨v, hv, link⟩ := List.mem_flatMap.mp mem
      have eq : p.dst v = .go (p.src w) := by
        cases d : p.dst v <;> simp [d, outs] at link ⊢
        exact link.symm
      have inc := p.progress v _ eq
      exact ih v hv (by omega)
  cases ws with
  | nil => rfl
  | cons w ws => exact (absent (p.rank (p.src w) + 1) w (by simp) (by omega)).elim

/-- Remove one matched occurrence, recurse on the remaining multiset, and
    force the last visit to have no successor. No tree-unfolding assumption. -/
theorem linearize (root : A) (ws : List W) (h : balanced p root ws) :
    ∃ ordered b, ws.Perm ordered ∧ Run (edge p) (.go root) ordered (.halt b) := by
  suffices aux : ∀ fuel : Nat, ∀ (a : A) (xs : List W), xs.length < fuel →
      balanced p a xs →
      ∃ ys b, xs.Perm ys ∧ Run (edge p) (.go a) ys (.halt b) from
    aux (ws.length + 1) root ws (by omega) h
  intro fuel
  induction fuel with
  | zero => intros; omega
  | succ n ih =>
    intro a xs bound bal
    unfold balanced at bal
    have mem := bal.mem_iff.mp (List.mem_cons_self (a := a))
    obtain ⟨w, hw, eq⟩ := List.mem_map.mp mem
    obtain ⟨left, right, rfl⟩ := List.mem_iff_append.mp hw
    let tail := left ++ right
    have reorder : (left ++ w :: right).Perm (w :: tail) := List.perm_middle
    have small : tail.length < n := by
      have len := reorder.length_eq
      simp only [List.length_cons] at len
      omega
    have rest := ((List.Perm.cons a (perm_flat reorder.symm (fun v => outs (p.dst v)))).trans
      (bal.trans (reorder.map p.src)))
    rw [List.flatMap_cons, List.map_cons, eq] at rest
    have balance := rest.cons_inv
    cases d : p.dst w with
    | halt b =>
      rw [d] at balance
      have empty : tail = [] := no_junk p balance
      rw [empty] at reorder
      exact ⟨[w], b, reorder, Run.cons (t := .halt b) ⟨congrArg Next.go eq.symm, d.symm⟩ (.nil _)⟩
    | go next =>
      rw [d] at balance
      obtain ⟨ys, b, perm, chain⟩ := ih next tail small balance
      exact ⟨w :: ys, b, reorder.trans (perm.cons w),
        Run.cons ⟨congrArg Next.go eq.symm, d.symm⟩ chain⟩

end ZkEvm.Spine
