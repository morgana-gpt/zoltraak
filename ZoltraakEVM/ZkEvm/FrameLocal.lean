import ZkEvm.Context

/-! Frame-local resources. `Context.ctrl` authenticates the frame on each action.
    Each resource has its own selector, transition and fresh state. -/
set_option autoImplicit false
namespace ZkEvm.FrameLocal
open Context

variable {K E S A : Type}

/-- Select the operations on one resource inside one frame. -/
def action (select : E → Option A) (i : Nat) : Event K E → Option A
  | .act j e => if i = j then select e else none
  | _ => none

def project (select : E → Option A) (i : Nat) (es : List (Event K E)) : List A :=
  es.filterMap (action select i)

/-- Per-frame backend contract. No final value is observable. -/
def valid (base : Step S A) (init : S) (select : E → Option A)
    (es : List (Event K E)) : Prop :=
  ∀ i, ∃ t, Run base init (project select i es) t

/-- Online specification with ghost slots. An empty action forces equality
    of the old and new slot, including on all call and return events. -/
def step (base : Step S A) (select : E → Option A) : Step (Nat → S) (Event K E) :=
  fun s e t => ∀ i, Run base (s i) (action select i e).toList (t i)

private theorem empty {base : Step S A} {x y : S} (h : Run base x [] y) : x = y := by
  cases h
  rfl

private theorem peel {base : Step S A} {x z : S} {select : E → Option A}
    {i : Nat} {e : Event K E} {es : List (Event K E)} :
    Run base x (project select i (e :: es)) z ↔
      ∃ y, Run base x (action select i e).toList y ∧ Run base y (project select i es) z := by
  have eq : project select i (e :: es) =
      (action select i e).toList ++ project select i es := by
    cases ha : action select i e <;> simp [project, ha]
  rw [eq]
  constructor
  · cases action select i e with
    | none => exact fun h => ⟨_, .nil _, h⟩
    | some a =>
      intro h
      cases h with
      | cons h t => exact ⟨_, .cons h (.nil _), t⟩
  · rintro ⟨_, h, t⟩
    exact h.append t

/-- Splitting preserves endpoints and every read reply, even when a caller's
    subsequence is interrupted by a nested call. -/
theorem run_iff (base : Step S A) (select : E → Option A) (s t : Nat → S)
    (es : List (Event K E)) :
    Run (step base select) s es t ↔ ∀ i, Run base (s i) (project select i es) (t i) := by
  induction es generalizing s with
  | nil =>
    constructor
    · intro h
      cases h
      exact fun _ => .nil _
    · intro h
      have eq : s = t := funext (fun i => empty (h i))
      subst t
      exact .nil _
  | cons e es ih =>
    constructor
    · intro h i
      cases h with
      | cons a b => exact peel.mpr ⟨_, a i, (ih _).mp b i⟩
    · intro h
      obtain ⟨m, hm⟩ := Classical.skolem.mp (fun i => peel.mp (h i))
      exact .cons (t := m) (fun i => (hm i).1) ((ih m).mpr (fun i => (hm i).2))

theorem online_iff (base : Step S A) (init : S) (select : E → Option A)
    (es : List (Event K E)) :
    (∃ t, Run (step base select) (fun _ => init) es t) ↔ valid base init select es := by
  simp only [run_iff, valid]
  exact Classical.skolem.symm

/-! The following facts justify retaining dead slots as ghost state.
    Allocation is monotone. Live frames are strictly ordered by birth time. -/
private def chain : Nat → List (Nat × K) → Prop
  | _, [] => True
  | i, (j,_) :: xs => j < i ∧ chain j xs

private def ordered (c : Control K) : Prop := c.active < c.fresh ∧ chain c.active c.stack

private def live (c : Control K) (i : Nat) : Prop :=
  i = c.active ∨ ∃ k, (i,k) ∈ c.stack

private theorem older {i j : Nat} {k : K} {xs : List (Nat × K)}
    (h : chain j xs) (mem : (i,k) ∈ xs) : i < j := by
  induction xs generalizing j with
  | nil => cases mem
  | cons x xs ih =>
    rcases x with ⟨p, saved⟩
    simp only [chain] at h
    rcases List.mem_cons.mp mem with eq | rest
    · cases eq
      exact h.1
    · exact Nat.lt_trans (ih h.2 rest) h.1

variable [DecidableEq K] {limit : Nat} {c d : Control K} {es : List (Event K E)}

/-- No transition revives an old frame. -/
private theorem advance {e : Event K E} (hc : ordered c) (h : ctrl limit c e d)
    (select : E → Option A) :
    ordered d ∧ c.fresh ≤ d.fresh ∧
      (∀ i, i < c.fresh → live d i → live c i) ∧
      (∀ i, i ≠ c.active → action select i e = none) := by
  cases e with
  | act j op =>
    obtain ⟨eq, heq⟩ := Option.ite_none_right_eq_some.mp h
    cases heq
    subst j
    exact ⟨hc, Nat.le_refl _, fun _ _ hi => hi, fun _ hi => by simp [action, hi]⟩
  | enter p f k =>
    obtain ⟨⟨hp,hf,_⟩, heq⟩ := Option.ite_none_right_eq_some.mp h
    cases heq
    subst p f
    refine ⟨⟨Nat.lt_succ_self _, hc.1, hc.2⟩, Nat.le_succ _, ?_, fun _ _ => rfl⟩
    intro i hi h
    rcases h with eq | ⟨x, hx⟩
    · exact absurd eq (Nat.ne_of_lt hi)
    rcases List.mem_cons.mp hx with eq | mem
    · exact .inl (congrArg Prod.fst eq)
    · exact .inr ⟨x, mem⟩
  | leave f p k why =>
    obtain ⟨⟨_,top⟩, heq⟩ := Option.ite_none_right_eq_some.mp h
    cases heq
    cases hx : c.stack with
    | nil => simp [hx] at top
    | cons x xs =>
      simp [hx] at top
      subst x
      have cs := hc.2
      rw [hx, chain] at cs
      refine ⟨⟨Nat.lt_trans cs.1 hc.1, ?_⟩, Nat.le_refl _, ?_, fun _ _ => rfl⟩
      · simpa [hx] using cs.2
      · simp [live, hx]
        grind

private theorem bounds (hc : ordered c) (h : Run (ctrl limit) c es d)
    (select : E → Option A) :
    ordered d ∧ c.fresh ≤ d.fresh ∧
      (∀ i, d.fresh ≤ i → project select i es = []) ∧
      (∀ j, j < c.fresh → live d j → live c j ∧
        ∀ i, i < j → project select i es = []) := by
  induction h with
  | nil => exact ⟨hc, Nat.le_refl _, fun _ _ => rfl, fun _ _ hl => ⟨hl, fun _ _ => rfl⟩⟩
  | @cons c e m es d first _ ih =>
    obtain ⟨hm, cm, past, idle⟩ := advance hc first select
    obtain ⟨hd, md, fresh, olderLive⟩ := ih hm
    have cd := Nat.le_trans cm md
    refine ⟨hd, cd, ?_, ?_⟩
    · intro i hi
      have skip := idle i (Nat.ne_of_gt (Nat.lt_of_lt_of_le hc.1 (Nat.le_trans cd hi)))
      simpa [project, skip] using fresh i hi
    · intro j hj hl
      obtain ⟨here, hidden⟩ := olderLive j (Nat.lt_of_lt_of_le hj cm) hl
      have alive := past j hj here
      refine ⟨alive, ?_⟩
      intro i hi
      have olderParent : j ≤ c.active := by
        rcases alive with eq | ⟨k,hk⟩
        · exact Nat.le_of_eq eq
        · exact Nat.le_of_lt (older hc.2 hk)
      have skip := idle i (by omega)
      simpa [project, skip] using hidden i hi

variable {p f : Nat} {k : K} {a b : Control K} {why : Exit}
  {base : Step S A} {select : E → Option A} {init : S} {s t : Nat → S}

/-- A freshly allocated child sees the default, even if its storage owner
    and code address are identical to its parent's. -/
theorem fresh (pre : Run (ctrl limit) ({} : Control K) es a)
    (push : ctrl limit a (Event.enter (E := E) p f k) c)
    (localRun : Run (step base select) (fun _ => init) (es ++ [.enter p f k]) t) :
    t f = init := by
  obtain ⟨⟨_,hf,_⟩, _⟩ := Option.ite_none_right_eq_some.mp push
  have unseen := (bounds (c := {}) ⟨Nat.zero_lt_succ _, trivial⟩ pre select).2.2.1 f (Nat.le_of_eq hf)
  have r := (run_iff _ _ _ _ _).mp localRun f
  simp only [project, List.filterMap_append, List.filterMap_cons, List.filterMap_nil, action, List.append_nil] at unseen r
  rw [unseen] at r
  exact (empty r).symm

/-- A child and all its descendants leave the caller's slot unchanged on
    every exit kind. Output copying occurs afterwards in the parent's scope. -/
theorem resume {body : List (Event K E)} (pre : Run (ctrl limit) ({} : Control K) es a)
    (push : ctrl limit a (Event.enter (E := E) p f k) c)
    (inner : Run (ctrl limit) c body d)
    (pop : ctrl limit d (Event.leave (E := E) f p k why) b)
    (localRun : Run (step base select) s (.enter p f k :: body ++ [.leave f p k why]) t) :
    t p = s p := by
  have ha := (bounds (c := {}) ⟨Nat.zero_lt_succ _, trivial⟩ pre select).1
  have hc := (advance ha push select).1
  obtain ⟨⟨hp,hf,_⟩, eq⟩ := Option.ite_none_right_eq_some.mp push
  obtain ⟨⟨active,_⟩,_⟩ := Option.ite_none_right_eq_some.mp pop
  have lt : p < f := hp ▸ hf ▸ ha.1
  have old : f < c.fresh := by cases eq; exact Nat.lt_succ_self _
  have unseen := ((bounds hc inner select).2.2.2 f old (.inl active.symm)).2 p lt
  have r := (run_iff _ _ _ _ _).mp localRun p
  simp only [project, List.filterMap_append, List.filterMap_cons, List.filterMap_nil, action, List.append_nil] at unseen r
  rw [unseen] at r
  exact (empty r).symm

private theorem inactive {f : Nat} (hc : ordered c) (old : f < c.fresh)
    (gone : ¬ live c f) (h : Run (ctrl limit) c es d) (select : E → Option A) :
    project select f es = [] := by
  induction h with
  | nil => rfl
  | cons first _ ih =>
    obtain ⟨hm, le, past, idle⟩ := advance hc first select
    have skip := idle f (fun eq => gone (.inl eq))
    have tail := ih hm (Nat.lt_of_lt_of_le old le) (fun hl => gone (past f old hl))
    simpa [project, skip] using tail

/-- After any return the child will never be addressed again. Its slot
    can be discarded without proving a final state or clearing any cells. -/
theorem retired {rest : List (Event K E)} (pre : Run (ctrl limit) ({} : Control K) es a)
    (pop : ctrl limit a (Event.leave (E := E) f p k why) b)
    (later : Run (ctrl limit) b rest d) (select : E → Option A) :
    project select f rest = [] := by
  have ha := (bounds (c := {}) ⟨Nat.zero_lt_succ _, trivial⟩ pre select).1
  obtain ⟨⟨h,top⟩,eq⟩ := Option.ite_none_right_eq_some.mp pop
  have hb := (advance ha pop select).1
  subst f
  cases eq
  refine inactive hb ha.1 ?_ later select
  cases hx : a.stack with
  | nil => simp [hx] at top
  | cons x xs =>
    simp [hx] at top
    subst x
    have cs := ha.2
    rw [hx, chain] at cs
    simp only [live, List.tail_cons]
    rintro (eq | ⟨_,mem⟩)
    · exact Nat.ne_of_gt cs.1 eq
    · exact Nat.lt_asymm cs.1 (older cs.2 mem)

end ZkEvm.FrameLocal
