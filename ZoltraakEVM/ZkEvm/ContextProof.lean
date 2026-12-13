import ZkEvm.Context

/-! Correctness of storing suspended continuations in KV slots indexed by depth. -/
set_option autoImplicit false
namespace ZkEvm.Context
variable {K E : Type}

private abbrev Cells (K : Type) := KV.Map Nat (Slot K)

private def Stored (xs : List (Nat × K)) (m : Cells K) : Prop :=
  ∀ i, i < xs.length → m i = xs.reverse[i]?

/-- The top slot must contain the caller and the entire saved continuation. -/
private theorem Stored.pop {x : Nat × K} {xs : List (Nat × K)} {m : Cells K}
    (h : Stored (x :: xs) m) : m xs.length = some x ∧ Stored xs m := by
  constructor
  · simpa [List.getElem?_append] using h xs.length (by simp)
  · intro i hi
    simpa [List.getElem?_append, hi] using h i (by simp; omega)

/-- The first inactive slot may contain stale data. The next push replaces it. -/
private theorem Stored.push {xs : List (Nat × K)} {m : Cells K}
    (h : Stored xs m) (x : Nat × K) :
    Stored (x :: xs) (KV.put m xs.length (some x)) := by
  intro i hi
  simp only [List.length_cons] at hi
  by_cases old : i < xs.length
  · simp [List.getElem?_append, old, KV.other _ _ _ _ (Nat.ne_of_lt old), h i old]
  · have eq : i = xs.length := by omega
    simp [eq]

private def pack (s : Control K) (m : Cells K) : Cursor × Cells K :=
  (⟨s.active, s.fresh, s.stack.length⟩, m)

private def update (s : Control K) (m : Cells K) : Event K E → Cells K
  | .enter p _ k => KV.put m s.stack.length (some (p,k))
  | _ => m

private theorem noOps {m n : Cells K} : Run KV.step m [] n ↔ m = n := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem oneOp {m n : Cells K} {op : KV.Op Nat (Slot K)} :
    Run KV.step m [op] n ↔ KV.step m op n := by
  constructor
  · intro h; cases h with
    | cons first tail => cases tail; exact first
  · intro h; exact .cons h (.nil _)

variable [DecidableEq K]

private theorem indexed_iff (limit : Nat) (s : Control K) (m : Cells K)
    (h : Stored s.stack m) (e : Event K E) (t : Cursor × Cells K) :
    indexed limit (pack s m) e t ↔
      ∃ s', ctrl limit s e s' ∧ t = pack s' (update s m e) := by
  rcases t with ⟨c,n⟩
  cases e with
  | act id op =>
    by_cases valid : id = s.active
    · subst id
      simp [indexed, pack, lower, noOps, ctrl, move, update, and_assoc, exists_and_left, eq_comm]
    · simp [indexed, pack, lower, ctrl, move, valid, Ne.symm valid]
  | enter p child k =>
    by_cases valid : s.active = p ∧ s.fresh = child ∧ s.stack.length < limit
    · simp [indexed, pack, lower, oneOp, KV.step, ctrl, move, update, valid,
        and_assoc, exists_and_left, eq_comm]
    · simp [indexed, pack, lower, ctrl, move, valid]
  | leave child p k why =>
    cases hx : s.stack with
    | nil => simp [indexed, pack, lower, ctrl, move, hx]
    | cons x xs =>
      rw [hx] at h
      by_cases valid : s.active = child
      · simp [indexed, pack, lower, oneOp, KV.step, ctrl, move, update, valid,
          hx, h.pop.1, and_assoc, exists_and_left, eq_comm]
        exact and_left_comm
      · simp [indexed, pack, lower, ctrl, move, valid]


private theorem preserve {limit : Nat} {s s' : Control K} {m : Cells K}
    {e : Event K E} (h : Stored s.stack m) (step : ctrl limit s e s') :
    rep s' (pack s' (update s m e)) := by
  refine ⟨rfl, ?_⟩
  cases e with
  | act id op =>
    obtain ⟨_,eq⟩ := Option.ite_none_right_eq_some.mp step
    cases eq
    exact h
  | enter p c k =>
    obtain ⟨_,eq⟩ := Option.ite_none_right_eq_some.mp step
    cases eq
    exact h.push (p, k)
  | leave c p k why =>
    obtain ⟨ok,eq⟩ := Option.ite_none_right_eq_some.mp step
    cases eq
    change Stored s.stack.tail m
    cases hx : s.stack with
    | nil => simp [hx] at ok
    | cons x xs =>
      rw [hx] at h
      exact h.pop.2

/-- The indexed manager accepts exactly the same control events as the
    stack model, including wrong-continuation and underflow checks. -/
theorem indexedCorrect (K E : Type) [DecidableEq K] (limit : Nat) :
    IndexedCorrect K E limit := by
  constructor
  · rintro s ⟨c,m⟩ e t' ⟨eq, h⟩ step
    change c = _ at eq
    subst c
    obtain ⟨s', valid, rfl⟩ := (indexed_iff limit s m h e t').mp step
    exact ⟨s', valid, preserve h valid⟩
  · rintro s ⟨c,m⟩ e s' ⟨eq, h⟩ step
    change c = _ at eq
    subst c
    exact ⟨_, (indexed_iff limit s m h e _).mpr ⟨s', step, rfl⟩, preserve h step⟩

end ZkEvm.Context
