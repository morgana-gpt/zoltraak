import ZkEvm.Store

/-! An offline KV service using a single permutation of timestamped cells.
    Keys are sparse. Only the key type needs decidable equality.
    Every access, even a read, consumes the current cell and issues a new one. -/
set_option autoImplicit false
namespace ZkEvm.MemoryBus
open KV
variable {K V : Type}

def key : Op K V → K
  | .read k _ | .write k _ | .exchange k _ _ => k

/-- The read reply or the newly written value. -/
def value : Op K V → V
  | .read _ v | .write _ v | .exchange _ _ v => v

def valid (op : Op K V) (old : V) : Prop :=
  match op with
  | .read _ v | .exchange _ v _ => old = v
  | .write .. => True

abbrev Token (K V : Type) := K × Nat × V

structure Row (K V : Type) where
  op : Op K V
  time : Nat
  prev : Nat
  old : V

def takeCell (r : Row K V) : Token K V := (key r.op, r.prev, r.old)
def giveCell (r : Row K V) : Token K V := (key r.op, r.time, value r.op)

def cells (keys : List K) (clock : K → Nat) (m : Map K V) : List (Token K V) :=
  keys.map (fun k => (k, clock k, m k))

def ordered (t : Nat) : List (Row K V) → Prop
  | [] => True
  | r :: rs => r.time = t ∧ r.prev < t ∧ valid r.op r.old ∧ ordered (t+1) rs

/-- Public boundaries fix the initial and final values. Final timestamps are
    unconstrained except by balance. Off-list cells have no representation on the bus. -/
def fromTime (keys : List K) (t : Nat) (clock : K → Nat)
    (m : Map K V) (ops : List (Op K V)) (fin : Map K V) : Prop :=
  (∀ k, k ∉ keys → fin k = m k) ∧
  ∃ rs : List (Row K V), ∃ ft : K → Nat,
    rs.map Row.op = ops ∧ ordered t rs ∧
    (cells keys clock m ++ rs.map giveCell).Perm (rs.map takeCell ++ cells keys ft fin)

def certificate (keys : List K) := fromTime (V := V) keys 1 (fun _ => 0)

/-- Every issued token on a suffix has a timestamp at least its starting time. -/
private theorem timeLower {t : Nat} {rs : List (Row K V)} (h : ordered t rs)
    (r : Row K V) (mem : r ∈ rs) : t ≤ r.time := by
  induction rs generalizing t with
  | nil => cases mem
  | cons a rs ih =>
    rcases List.mem_cons.mp mem with rfl | tail
    · exact Nat.le_of_eq h.1.symm
    · exact Nat.le_trans (Nat.le_succ _) (ih h.2.2.2 tail)

private theorem lookup {keys : List K} {clock : K → Nat} {m : Map K V} {k : K} {p : Nat} {v : V}
    (h : (k,p,v) ∈ cells keys clock m) : clock k = p ∧ m k = v := by
  obtain ⟨a, _, eq⟩ := List.mem_map.mp h
  simp only [Prod.mk.injEq] at eq
  exact eq.1 ▸ eq.2

/-- The first receipt is strictly earlier than every remaining issue.
    It must consume a boundary cell even if later rows are malicious. -/
private theorem predecessor {keys : List K} {clock : K → Nat} {m : Map K V}
    {t : Nat} {r : Row K V} {rs : List (Row K V)}
    (ok : ordered t (r :: rs))
    (mem : takeCell r ∈ cells keys clock m ++ (r :: rs).map giveCell) :
    clock (key r.op) = r.prev ∧ m (key r.op) = r.old := by
  rcases List.mem_append.mp mem with boundary | future
  · exact lookup boundary
  · obtain ⟨x, hx, sent⟩ := List.mem_map.mp future
    have eq : x.time = r.prev := congrArg (fun tok => tok.2.1) sent
    have earlier : r.prev < t := ok.2.1
    exact False.elim ((Nat.not_lt_of_ge (timeLower ok x hx)) (eq.symm ▸ earlier))

variable [DecidableEq K]

/-- Split off one live cell. The untouched keys carry their old timestamps and values. -/
private theorem replaceCell {keys : List K} {k : K} (uniq : keys.Nodup) (mem : k ∈ keys)
    (clock : K → Nat) (m : Map K V) (t : Nat) (v : V) (tail : List (Token K V)) :
    (cells keys clock m ++ (k,t,v) :: tail).Perm
      ((k,clock k,m k) :: (cells keys (put clock k t) (put m k v) ++ tail)) := by
  have same : cells (keys.erase k) (put clock k t) (put m k v) =
      cells (keys.erase k) clock m := by
    apply List.map_congr_left
    intro j hj
    have ne : j ≠ k := fun eq => uniq.not_mem_erase (eq ▸ hj)
    simp [put, ne]
  have move (c : K → Nat) (s : Map K V) :
      (cells keys c s).Perm ((k,c k,s k) :: cells (keys.erase k) c s) :=
    (List.perm_cons_erase mem).map (fun j => (j,c j,s j))
  have finish := move (put clock k t) (put m k v)
  rw [same, KV.same, KV.same] at finish
  apply ((move clock m).append_right _).trans
  exact List.Perm.cons _ (List.perm_middle.trans (finish.symm.append_right tail))

theorem kvStep (m n : Map K V) (op : Op K V) :
    KV.step m op n ↔ valid op (m (key op)) ∧ n = put m (key op) (value op) := by
  cases op with
  | read k v =>
    have id : put m k (m k) = m := by
      funext j
      by_cases eq : j = k <;> simp [put, eq]
    simp only [step, valid, key, value]
    exact and_congr_right (fun eq => by rw [← eq, id])
  | write | exchange => simp [step, valid, key, value]

/-- The timestamp map is a proof device during elimination. A row consumes the
    current cell at its key, then the induction hypothesis sees the updated cell. -/
theorem exactFrom (keys : List K) (uniq : keys.Nodup)
    (m : Map K V) (ops : List (Op K V)) (fin : Map K V)
    (cover : ∀ op ∈ ops, key op ∈ keys) (t : Nat) (clock : K → Nat)
    (past : ∀ k ∈ keys, clock k < t) :
    Run KV.step m ops fin ↔ fromTime keys t clock m ops fin := by
  induction ops generalizing t clock m with
  | nil =>
    constructor
    · intro run
      cases run
      exact ⟨fun _ _ => rfl, [], clock, rfl, trivial, by simp⟩
    · rintro ⟨unchanged, rs, ft, same, _, balance⟩
      have nil : rs = [] := List.map_eq_nil_iff.mp same
      subst rs
      simp only [List.map_nil, List.append_nil, List.nil_append] at balance
      have eq : fin = m := by
        funext k
        by_cases mem : k ∈ keys
        · have cell : (k, clock k, m k) ∈ cells keys clock m :=
            List.mem_map.mpr ⟨k, mem, rfl⟩
          exact (lookup (balance.mem_iff.mp cell)).2
        · exact unchanged k mem
      rw [eq]
      exact .nil _
  | cons op ops ih =>
    have mem : key op ∈ keys := cover op (by simp)
    have later : ∀ p ∈ ops, key p ∈ keys := fun p hp => cover p (by simp [hp])
    have time : ∀ k ∈ keys, put clock (key op) t k < t+1 := by
      intro k hk
      by_cases eq : k = key op
      · simp [eq]
      · rw [other _ _ _ _ eq]
        exact Nat.lt_succ_of_lt (past k hk)
    have unseen (k : K) (h : k ∉ keys) : put m (key op) (value op) k = m k :=
      other _ _ _ _ (fun eq => h (eq.symm ▸ mem))
    have next := ih (put m (key op) (value op)) later (t+1) (put clock (key op) t) time
    have swap := replaceCell uniq mem clock m t (value op)
    constructor
    · intro run
      cases run with
      | cons step rest =>
        obtain ⟨ok, rfl⟩ := (kvStep _ _ _).mp step
        obtain ⟨unchanged, rs, ft, same, orderedTail, balance⟩ := next.mp rest
        let r : Row K V := ⟨op, t, clock (key op), m (key op)⟩
        refine ⟨fun k h => (unchanged k h).trans (unseen k h), r :: rs, ft,
          by simp [r, same], ⟨rfl, past _ mem, ok, orderedTail⟩, ?_⟩
        exact (swap (rs.map giveCell)).trans (balance.cons (takeCell r))
    · rintro ⟨unchanged, rs, ft, same, ok, balance⟩
      cases rs with
      | nil => contradiction
      | cons r rs =>
        obtain ⟨rfl, tail⟩ := List.cons.inj same
        have first := predecessor ok (balance.mem_iff.mpr (by simp))
        have stamp := ok.1
        have read := ok.2.2.1
        rw [← first.2] at read
        apply Run.cons ((kvStep _ _ _).mpr ⟨read, rfl⟩)
        refine next.mpr ⟨fun k h => (unchanged k h).trans (unseen k h).symm, rs, ft,
          tail, ok.2.2.2, ?_⟩
        have gave : giveCell r = (key r.op,t,value r.op) := by simp [giveCell, stamp]
        have got : takeCell r = (key r.op,clock (key r.op),m (key r.op)) := by
          simp [takeCell, first]
        rw [List.map_cons, List.map_cons, List.cons_append, gave, got] at balance
        exact ((swap (rs.map giveCell)).symm.trans balance).cons_inv

theorem correct (keys : List K) (uniq : keys.Nodup)
    (m : Map K V) (ops : List (Op K V)) (fin : Map K V)
    (cover : ∀ op ∈ ops, key op ∈ keys) :
    Run KV.step m ops fin ↔ certificate keys m ops fin :=
  exactFrom keys uniq m ops fin cover 1 (fun _ => 0) (by simp)

/-- Canonical support for a single trace. A witness generator may instead
    supply any verified cover to 'correct', including additional untouched keys. -/
def touched : List (Op K V) → List K
  | [] => []
  | op :: ops =>
    let rest := touched ops
    if key op ∈ rest then rest else key op :: rest

theorem touched_unique (ops : List (Op K V)) : (touched ops).Nodup := by
  induction ops with
  | nil => exact .nil
  | cons op ops ih =>
    simp only [touched]
    split
    · exact ih
    · exact List.nodup_cons.mpr ⟨by assumption, ih⟩

theorem touched_exact (ops : List (Op K V)) (k : K) :
    k ∈ touched ops ↔ ∃ op ∈ ops, key op = k := by
  induction ops with
  | nil => simp [touched]
  | cons op ops ih =>
    simp only [touched, List.mem_cons, or_and_right, exists_or, exists_eq_left, ← ih]
    split
    · rename_i h
      exact ⟨Or.inr, fun x => x.elim (fun eq => eq ▸ h) id⟩
    · simp [eq_comm]

theorem sparse (m : Map K V) (ops : List (Op K V)) (fin : Map K V) :
    Run KV.step m ops fin ↔ certificate (touched ops) m ops fin :=
  correct _ (touched_unique ops) m ops fin (fun op h => (touched_exact ops _).mpr ⟨op,h,rfl⟩)

end ZkEvm.MemoryBus
