import ZkEvm.Resources
import ZkEvm.Offline

/-! Ordinary RAM for one operand stack. Slot 0 holds the bottom word.
    Popping a word leaves stale data that cannot be read until overwritten. -/
set_option autoImplicit false
namespace ZkEvm.Evm.StackRam

abbrev Cells := KV.Map Nat Word
abbrev Access := KV.Op Nat Word

/-- Read the consumed prefix from top to bottom. -/
def pops (height : Nat) : List Word → List Access
  | [] => []
  | x :: xs => .read (height - 1) x :: pops (height - 1) xs

/-- Install the replacement from bottom to top. -/
def pushes (base : Nat) : List Word → List Access
  | [] => []
  | x :: xs => pushes base xs ++ [.write (base + xs.length) x]

def emit : History.Emit Nat Stack.Op Access
  | h, .replace xs ys, ops, k =>
    xs.length ≤ h ∧ k = h - xs.length + ys.length ∧ k ≤ 1024 ∧
    ops = pops h xs ++ pushes (h - xs.length) ys
  | h, .peek i v, ops, k => i < h ∧ k = h ∧ ops = [.read (h - (i+1)) v]
  | h, .height n, ops, k => h = n ∧ k = h ∧ ops = []

def indexed : Step (Nat × Cells) Stack.Op :=
  fun s op t => ∃ ops, emit s.1 op ops t.1 ∧ Run KV.step s.2 ops t.2

def Stored : Stack.State → Cells → Prop
  | [], _ => True
  | x :: xs, m => m xs.length = x ∧ Stored xs m

def rep (s : Stack.State) (t : Nat × Cells) : Prop :=
  t.1 = s.length ∧ Stored s t.2

variable {m n : Cells} {s : Stack.State}

private theorem Stored.write (h : Stored s m) (x : Word) (i : Nat) (hi : s.length ≤ i) :
    Stored s (KV.put m i x) := by
  induction s with
  | nil => trivial
  | cons a as ih =>
    simp only [List.length_cons] at hi
    rw [Stored] at h ⊢
    rw [KV.other _ _ _ _ (by omega)]
    exact ⟨h.1, ih h.2 (by omega)⟩

private theorem Stored.drop (xs : List Word) (h : Stored (xs ++ s) m) : Stored s m := by
  induction xs with
  | nil => exact h
  | cons x xs ih => rw [List.cons_append, Stored] at h; exact ih h.2

private theorem Stored.peek (h : Stored s m) (i : Nat) (x : Word) :
    s[i]? = some x ↔ i < s.length ∧ m (s.length - (i+1)) = x := by
  induction s generalizing i with
  | nil => simp
  | cons a as ih =>
    rw [Stored] at h
    cases i <;> simp [h.1, ih h.2]

private theorem noOps : Run KV.step m [] n ↔ m = n := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem headOp {op : Access} {ops : List Access} :
    Run KV.step m (op :: ops) n ↔ ∃ t, KV.step m op t ∧ Run KV.step t ops n := by
  constructor
  · intro h; cases h with | cons a b => exact ⟨_, a, b⟩
  · rintro ⟨_, a, b⟩; exact .cons a b

private theorem reads (h : Stored s m) (xs : List Word) :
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

private theorem writes (h : Stored s m) (ys : List Word) :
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

theorem simulation : Simulation Stack.step indexed rep := by
  constructor
  · rintro s ⟨h,m⟩ op ⟨k,n⟩ ⟨rfl : h = s.length, store⟩ ⟨ops, emitted, run⟩
    change Stored s m at store
    change Run KV.step m ops n at run
    cases op with
    | replace xs ys =>
      obtain ⟨bound, height, cap, rfl⟩ := emitted
      obtain ⟨u, read, write⟩ := Run.splitAt (pops s.length xs)
        (pushes (s.length - xs.length) ys) run
      obtain ⟨rest, rfl, rfl⟩ := (reads store xs).mp ⟨bound, read⟩
      obtain ⟨v, unique, kept⟩ := writes (store.drop xs) ys
      simp only [List.length_append, Nat.add_sub_cancel_left] at write
      obtain rfl := (unique n).mp write
      have eq : k = (ys ++ rest).length := by simpa [Nat.add_comm] using height
      exact ⟨_, (Stack.replace_iff _ _ _ _).mpr ⟨rest,rfl,rfl,eq ▸ cap⟩, eq, kept⟩
    | peek i x =>
      obtain ⟨bound, rfl, rfl⟩ := emitted
      obtain ⟨eq, rfl⟩ : m (s.length - (i+1)) = x ∧ m = n := by
        simpa [headOp, noOps, KV.step, and_assoc] using run
      exact ⟨s, by simp [Stack.step, Stack.exec, (store.peek i x).mpr ⟨bound,eq⟩], rfl, store⟩
    | height v =>
      obtain ⟨eq,rfl,rfl⟩ := emitted
      obtain rfl := noOps.mp run
      exact ⟨s, by simp [Stack.step, Stack.exec]; exact eq, rfl, store⟩
  · rintro s ⟨h,m⟩ op t ⟨rfl : h = s.length, store⟩ step
    change Stored s m at store
    cases op with
    | replace xs ys =>
      obtain ⟨rest, rfl, rfl, bound⟩ := (Stack.replace_iff _ _ _ _).mp step
      obtain ⟨n, run, kept⟩ := writes (store.drop xs) ys
      obtain ⟨len, read⟩ := (reads (n := m) store xs).mpr ⟨rest, rfl, rfl⟩
      refine ⟨((ys ++ rest).length, n), ⟨_, ?_, read.append ((run n).mpr rfl)⟩, rfl, kept⟩
      exact ⟨len, by simp [Nat.add_comm], bound, by simp⟩
    | peek i x =>
      simp [Stack.step, Stack.exec, store.peek] at step
      obtain ⟨⟨bound,eq⟩, rfl⟩ := step
      exact ⟨(s.length, m), ⟨_, ⟨bound, rfl, rfl⟩, .cons ⟨eq, rfl⟩ (.nil _)⟩, rfl, store⟩
    | height v =>
      simp [Stack.step, Stack.exec] at step
      obtain ⟨eq,rfl⟩ := step
      exact ⟨(s.length,m), ⟨[], ⟨eq,rfl,rfl⟩, .nil _⟩, rfl, store⟩

/-- No final height or word is observed when this frame is discarded. -/
def check (xs : List Stack.Op) : Prop :=
  ∃ h ops t, History.Emits emit 0 xs ops h ∧ Offline.check (fun _ => 0) ops t

theorem correct (xs : List Stack.Op) :
    (∃ t, Run Stack.step Stack.init xs t) ↔ check xs := by
  have init : rep Stack.init (0, fun _ => 0) := ⟨rfl, trivial⟩
  have flatten := History.collect indexed KV.step emit id
    (fun _ _ eq => eq) (fun d u => ⟨(d,u),rfl⟩) (fun _ _ _ => Iff.rfl)
    (0,fun _ => 0) xs
  constructor
  · rintro ⟨t, run⟩
    obtain ⟨⟨h,m⟩, path, _⟩ := simulation.encode init run
    obtain ⟨ops, emitted, mem⟩ := (flatten _).mp path
    exact ⟨h,ops,m,emitted,(Offline.faithful _ _ _).mp mem⟩
  · rintro ⟨h,ops,m,emitted,mem⟩
    obtain ⟨t, run, _⟩ := simulation.decode init ((flatten (h,m)).mpr
      ⟨ops,emitted,(Offline.faithful _ _ _).mpr mem⟩)
    exact ⟨t, run⟩

end ZkEvm.Evm.StackRam
