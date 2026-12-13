import ZkEvm.History

/-! Typed Stacklets for application data, suspended callers and private logs.
The top is the list head. Reset drops a whole stack without reading stale cells.
A height limit, when needed, belongs to the caller's local constraints. -/
set_option autoImplicit false
namespace ZkEvm.IR.Stack
variable {V : Type}

inductive Op (V : Type) where
  | replace (taken put : List V)
  | peek (depth : Nat) (value : V)
  | height (n : Nat)
  | reset

def step : Step (List V) (Op V)
  | s, .replace xs ys, t => ∃ rest, s = xs ++ rest ∧ t = ys ++ rest
  | s, .peek i x, t => s[i]? = some x ∧ t = s
  | s, .height n, t => s.length = n ∧ t = s
  | _, .reset, t => t = []

abbrev Cells (V : Type) := KV.Map Nat (Option V)
abbrev Access (V : Type) := KV.Op Nat (Option V)

/-- Read the consumed prefix from top to bottom. -/
def pops (height : Nat) : List V → List (Access V)
  | [] => []
  | x :: xs => .read (height - 1) (some x) :: pops (height - 1) xs

/-- Install the replacement from bottom to top. -/
def pushes (base : Nat) : List V → List (Access V)
  | [] => []
  | x :: xs => pushes base xs ++ [.write (base + xs.length) x]

def emit : History.Emit Nat (Op V) (Access V)
  | h, .replace xs ys, ops, k =>
    xs.length ≤ h ∧ k = h - xs.length + ys.length ∧
    ops = pops h xs ++ pushes (h - xs.length) ys
  | h, .peek i v, ops, k => i < h ∧ k = h ∧ ops = [.read (h - (i+1)) (some v)]
  | _, .reset, ops, k => k = 0 ∧ ops = []
  | h, .height n, ops, k => h = n ∧ k = h ∧ ops = []

def indexed : Step (Nat × Cells V) (Op V) :=
  fun s op t => ∃ ops, emit s.1 op ops t.1 ∧ Run KV.step s.2 ops t.2

def Stored : (List V) → Cells V → Prop
  | [], _ => True
  | x :: xs, m => m xs.length = some x ∧ Stored xs m

def rep (s : (List V)) (t : Nat × Cells V) : Prop :=
  t.1 = s.length ∧ Stored s t.2

variable {m n : Cells V} {s : (List V)}

private theorem Stored.write (h : Stored s m) (x : V) (i : Nat) (hi : s.length ≤ i) :
    Stored s (KV.put m i (some x)) := by
  induction s with
  | nil => trivial
  | cons a as ih =>
    simp only [List.length_cons] at hi
    rw [Stored] at h ⊢
    rw [KV.other _ _ _ _ (by omega)]
    exact ⟨h.1, ih h.2 (by omega)⟩

private theorem Stored.drop (xs : List V) (h : Stored (xs ++ s) m) : Stored s m := by
  induction xs with
  | nil => exact h
  | cons x xs ih => rw [List.cons_append, Stored] at h; exact ih h.2

private theorem Stored.peek (h : Stored s m) (i : Nat) (x : V) :
    s[i]? = some x ↔ i < s.length ∧ m (s.length - (i+1)) = some x := by
  induction s generalizing i with
  | nil => simp
  | cons a as ih =>
    rw [Stored] at h
    cases i <;> simp [h.1, ih h.2]

private theorem noOps : Run KV.step m [] n ↔ m = n := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem headOp {op : Access V} {ops : List (Access V)} :
    Run KV.step m (op :: ops) n ↔ ∃ t, KV.step m op t ∧ Run KV.step t ops n := by
  constructor
  · intro h; cases h with | cons a b => exact ⟨_, a, b⟩
  · rintro ⟨_, a, b⟩; exact .cons a b

private theorem reads (h : Stored s m) (xs : List V) :
    xs.length ≤ s.length ∧ Run KV.step m (pops s.length xs) n ↔
      ∃ rest, s = xs ++ rest ∧ m = n := by
  induction xs generalizing s with
  | nil => simp [pops, noOps]
  | cons x xs ih =>
    cases s with
    | nil => simp
    | cons a as =>
      rw [Stored] at h
      simp only [List.length_cons, Nat.succ_le_succ_iff, pops, Nat.add_sub_cancel,
        headOp, KV.step, h.1, List.cons_append, List.cons.injEq]
      simp [and_assoc, exists_and_left] at ih ⊢
      exact ⟨fun ⟨bound, eq, run⟩ => ⟨eq, (ih h.2).mp ⟨bound,run⟩⟩,
        fun ⟨eq,rest⟩ => let p := (ih h.2).mpr rest; ⟨p.1,eq,p.2⟩⟩

private theorem writes (h : Stored s m) (ys : List V) :
    ∃ t, (∀ u, Run KV.step m (pushes s.length ys) u ↔ t = u) ∧ Stored (ys ++ s) t := by
  induction ys with
  | nil => exact ⟨m, fun _ => noOps, h⟩
  | cons y ys ih =>
    obtain ⟨t, run, store⟩ := ih
    refine ⟨KV.put t (s.length + ys.length) y, ?_, ?_⟩
    · intro u
      constructor
      · intro r
        obtain ⟨mid, head, tail⟩ := Run.splitAt (pushes s.length ys)
          [.write (s.length + ys.length) y] r
        obtain rfl := (run mid).mp head
        simpa [headOp, KV.step, noOps] using tail
      · rintro rfl
        exact ((run t).mpr rfl).append (.cons (by rfl) (.nil _))
    · rw [List.cons_append, Stored]
      simp only [List.length_append, Nat.add_comm ys.length, KV.same]
      exact ⟨trivial, store.write _ _ (by simp [Nat.add_comm])⟩

theorem simulation : Simulation (step (V := V)) indexed rep := by
  constructor
  · rintro s ⟨h,m⟩ op ⟨k,n⟩ ⟨rfl : h = s.length, store⟩ ⟨ops, emitted, run⟩
    change Stored s m at store
    change Run KV.step m ops n at run
    cases op with
    | replace xs ys =>
      obtain ⟨bound, height, rfl⟩ := emitted
      obtain ⟨u, read, write⟩ := Run.splitAt (pops s.length xs)
        (pushes (s.length - xs.length) ys) run
      obtain ⟨rest, rfl, rfl⟩ := (reads store xs).mp ⟨bound, read⟩
      obtain ⟨v, unique, kept⟩ := writes (store.drop xs) ys
      simp only [List.length_append, Nat.add_sub_cancel_left] at write
      obtain rfl := (unique n).mp write
      have eq : k = (ys ++ rest).length := by simpa [Nat.add_comm] using height
      exact ⟨_, ⟨rest,rfl,rfl⟩, eq, kept⟩
    | peek i x =>
      obtain ⟨bound, rfl, rfl⟩ := emitted
      obtain ⟨eq, rfl⟩ : m (s.length - (i+1)) = some x ∧ m = n := by
        simpa [headOp, noOps, KV.step, and_assoc] using run
      exact ⟨s, by simp [step, (store.peek i x).mpr ⟨bound,eq⟩], rfl, store⟩
    | height v =>
      obtain ⟨eq,rfl,rfl⟩ := emitted
      obtain rfl := noOps.mp run
      exact ⟨s, by simp [step]; exact eq, rfl, store⟩
    | reset =>
      obtain ⟨rfl,rfl⟩ := emitted
      exact ⟨[],rfl,rfl,trivial⟩
  · rintro s ⟨h,m⟩ op t ⟨rfl : h = s.length, store⟩ pass
    change Stored s m at store
    cases op with
    | replace xs ys =>
      obtain ⟨rest, rfl, rfl⟩ := pass
      obtain ⟨n, run, kept⟩ := writes (store.drop xs) ys
      obtain ⟨len, read⟩ := (reads (n := m) store xs).mpr ⟨rest, rfl, rfl⟩
      refine ⟨((ys ++ rest).length, n), ⟨_, ?_, read.append ((run n).mpr rfl)⟩, rfl, kept⟩
      exact ⟨len, by simp [Nat.add_comm], by simp⟩
    | peek i x =>
      simp [step, store.peek] at pass
      obtain ⟨⟨bound,eq⟩, rfl⟩ := pass
      exact ⟨(t.length, m), ⟨_, ⟨bound, rfl, rfl⟩, .cons ⟨eq, rfl⟩ (.nil _)⟩, rfl, store⟩
    | height v =>
      simp [step] at pass
      obtain ⟨eq,rfl⟩ := pass
      exact ⟨(t.length,m), ⟨[], ⟨eq,rfl,rfl⟩, .nil _⟩, rfl, store⟩

    | reset =>
      change t = [] at pass
      subst t
      exact ⟨(0,m),⟨[],⟨rfl,rfl⟩,.nil _⟩,rfl,trivial⟩

/-- No final height or word is observed when this frame is discarded. -/
def check (xs : List (Op V)) : Prop :=
  ∃ h ops t, History.Emits emit 0 xs ops h ∧ Run KV.step (fun _ => none) ops t

theorem correct (xs : List (Op V)) :
    (∃ t, Run step ([] : List V) xs t) ↔ check xs := by
  have init : rep ([] : List V) (0, fun _ => none) := ⟨rfl, trivial⟩
  have flatten := History.collect indexed KV.step emit id
    (fun _ _ eq => eq) (fun d u => ⟨(d,u),rfl⟩) (fun _ _ _ => Iff.rfl)
    (0,fun _ => none) xs
  constructor
  · rintro ⟨t, run⟩
    obtain ⟨⟨h,m⟩, path, _⟩ := simulation.encode init run
    obtain ⟨ops, emitted, mem⟩ := (flatten _).mp path
    exact ⟨h,ops,m,emitted,mem⟩
  · rintro ⟨h,ops,m,emitted,mem⟩
    obtain ⟨t, run, _⟩ := simulation.decode init ((flatten (h,m)).mpr
      ⟨ops,emitted,mem⟩)
    exact ⟨t, run⟩

end ZkEvm.IR.Stack
