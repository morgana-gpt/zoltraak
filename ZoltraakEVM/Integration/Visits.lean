import RCSModel.AbstractPermCS
import Mathlib.Algebra.BigOperators.Fin

/-! Forget the ordering of physical component buckets, preserving exactly how
    often each component was used. This lemma is independent of EVM semantics. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open RCSModel.AbstractPermCS

variable {M W : Type} {n : Nat} {P : Program M n}

/-- A witness for one visit determines a component and both ordered port lists.
    The two clauses are local and do not assume a valid global execution. -/
structure Presentation (P : Program M n) (W : Type) where
  id : W → Fin n
  valid : W → Prop
  out : W → List M
  inp : W → List M
  read : ∀ i a, (P i).relation a → ∃ w, id w = i ∧ valid w ∧
    List.ofFn a.send = out w ∧ List.ofFn a.receive = inp w
  make : ∀ i w, id w = i → valid w → ∃ a, (P i).relation a ∧
    List.ofFn a.send = out w ∧ List.ofFn a.receive = inp w

namespace Presentation

private theorem sum_one {k : Nat} (f : Fin k → M) :
    (∑ i, ({f i} : Multiset M)) = ↑(List.ofFn f) := by
  induction k with
  | zero => simp
  | succ k ih =>
    rw [Fin.sum_univ_succ, ih (fun i => f i.succ), List.ofFn_succ]
    exact Multiset.coe_add [f 0] _

private theorem as_list {A : Type} (ws : List W) (f : W → List A) :
    (ws.map (fun w => (↑(f w) : Multiset A))).sum = ↑(ws.flatMap f) := by
  induction ws with
  | nil => rfl
  | cons w ws ih =>
    rw [List.map_cons, List.sum_cons, ih, List.flatMap_cons, Multiset.coe_add]

private theorem gather {A : Type} [AddCommMonoid A] (k : Fin n → Nat)
    (ws : ∀ i, Fin (k i) → W) (f : W → A) :
    (((List.ofFn fun i => List.ofFn (ws i)).flatten).map f).sum =
      ∑ i, ∑ j, f (ws i j) := by
  simp only [List.map_flatten, List.sum_flatten, List.map_ofFn, Fin.sum_ofFn, Function.comp_apply]

private theorem count_as_sum (ws : List W) (key : W → Fin n) (i : Fin n) :
    (ws.map key).count i = (ws.map fun w => if key w = i then 1 else 0).sum := by
  induction ws with
  | nil => rfl
  | cons w ws ih => simp [List.count_cons, ih, Nat.add_comm]

private def bucket (key : W → Fin n) (ws : List W) (i : Fin n) : List W :=
  ws.filter (fun w => key w == i)

private theorem bucket_len (key : W → Fin n) (ws : List W) (i : Fin n) :
    (bucket key ws i).length = (ws.map key).count i := by
  rw [List.count_eq_countP, List.countP_map, List.countP_eq_length_filter]
  rfl

private theorem distribute {A : Type} [AddCommMonoid A] (key : W → Fin n)
    (ws : List W) (f : W → A) :
    (∑ i, ∑ j : Fin (bucket key ws i).length, f ((bucket key ws i).get j)) =
      (ws.map f).sum := by
  have sum_bucket (xs : List W) :
      (∑ j : Fin xs.length, f (xs.get j)) = (xs.map f).sum := by
    conv => rhs; arg 1; arg 2; rw [← List.ofFn_getElem (xs := xs)]
    rw [List.map_ofFn, Fin.sum_ofFn]
    rfl
  simp only [sum_bucket]
  induction ws with
  | nil => simp [bucket]
  | cons w ws ih =>
    have split (i : Fin n) :
        ((bucket key (w :: ws) i).map f).sum =
          (if key w = i then f w else 0) + ((bucket key ws i).map f).sum := by
      by_cases h : key w = i <;> simp [bucket, h]
    simp only [split, Finset.sum_add_distrib, ih, List.map_cons, List.sum_cons]
    simp

variable (d : Presentation P W)

def feasible (s : Statement M) (k : Nat) (ws : List W) : Prop :=
  (∀ w ∈ ws, d.valid w) ∧ (∀ i, (ws.map d.id).count i ≤ k) ∧
    s.publicSend + ↑(ws.flatMap d.out) = s.publicReceive + ↑(ws.flatMap d.inp)

theorem flatten (s : Statement M) (k : Nat) :
    AcceptsWithin P k s ↔ ∃ ws, d.feasible s k ws := by
  classical
  constructor
  · rintro ⟨tr, cap, localOk, balance⟩
    choose w hid hvalid hout hin using fun i j => d.read i _ (localOk i j)
    let rows := (List.ofFn fun i => List.ofFn (w i)).flatten
    refine ⟨rows, ?_, ?_, ?_⟩
    · intro x hx
      obtain ⟨ys, hy, mem⟩ := List.mem_flatten.mp hx
      obtain ⟨i, rfl⟩ := List.mem_ofFn.mp hy
      obtain ⟨j, rfl⟩ := List.mem_ofFn.mp mem
      exact hvalid i j
    · intro i
      rw [count_as_sum, gather tr.n_cmp_inst w]
      simpa [hid] using cap i
    · rw [← as_list rows d.out, ← as_list rows d.inp,
          gather tr.n_cmp_inst w, gather tr.n_cmp_inst w]
      simpa only [sum_one, hout, hin] using balance
  · rintro ⟨rows, checked, cap, balance⟩
    let xs := bucket d.id rows
    have ok (i : Fin n) (j : Fin (xs i).length) :
        d.id ((xs i).get j) = i ∧ d.valid ((xs i).get j) := by
      have mem := List.mem_filter.mp (show (xs i).get j ∈ bucket d.id rows i from
        (xs i).get_mem j)
      exact ⟨eq_of_beq mem.2, checked _ mem.1⟩
    choose a localOk hout hin using fun i j => d.make i _ (ok i j).1 (ok i j).2
    refine ⟨⟨fun i => (xs i).length, a⟩, ?_, localOk, ?_⟩
    · intro i
      exact (bucket_len d.id rows i).le.trans (cap i)
    · rw [← as_list rows d.out, ← as_list rows d.inp,
          ← distribute d.id rows, ← distribute d.id rows] at balance
      simp only [sum_one, hout, hin]
      exact balance
end Presentation
end ZkEvm.Integration
