import ZkEvm.Pipeline

/-! A physical edge may stand for a short path. The single-step fallback proves
    coverage without requiring an optimal planner or a unique decomposition. -/
set_option autoImplicit false
namespace ZkEvm.Segments
open Dispatch

variable {S E R : Type} (a : Policy S E R)

/-- No stuttering. No skipped, reordered or invented completed requests. -/
def Spans (e : Edge S E R) (xs : List (Edge S E R)) : Prop :=
  xs ≠ [] ∧ Run (flow a.legal) (.go e.src) xs e.dst ∧ xs.flatMap Edge.events = e.events

theorem single (e : Edge S E R) (ok : a.legal e) : Spans a e [e] :=
  ⟨by simp, .cons ⟨rfl, ok, rfl⟩ (.nil _), by simp⟩

variable (admitted : Edge S E R → Prop)

theorem expand (sound : ∀ e, admitted e → ∃ xs, Spans a e xs)
    {s t es} (h : Run (flow admitted) s es t) :
    ∃ xs, Run (flow a.legal) s xs t ∧ xs.flatMap Edge.events = es.flatMap Edge.events ∧
      es.length ≤ xs.length := by
  induction h with
  | nil => exact ⟨[], .nil _, rfl, Nat.le_refl _⟩
  | @cons _ e _ es _ head _ ih =>
    obtain ⟨rfl, ok, rfl⟩ := head
    obtain ⟨xs, ne, first, same⟩ := sound e ok
    obtain ⟨ys, rest, tailEq, size⟩ := ih
    refine ⟨xs ++ ys, first.append rest, by simp [same, tailEq], ?_⟩
    have : 0 < xs.length := List.length_pos_iff.mpr ne
    rw [List.length_append, List.length_cons]
    omega

theorem retain (keep : ∀ e, a.legal e → admitted e)
    {s t es} (h : Run (flow a.legal) s es t) : Run (flow admitted) s es t := by
  induction h with
  | nil => exact .nil _
  | cons head _ ih => exact .cons ⟨head.1, keep _ head.2.1, head.2.2⟩ ih

theorem equivalent (sound : ∀ e, admitted e → ∃ xs, Spans a e xs)
    (keep : ∀ e, a.legal e → admitted e) :
    Exact (source a) (source {a with legal := admitted}) := by
  constructor
  · rintro q ⟨es, path, ok⟩
    obtain ⟨xs, run, same, _⟩ := expand a admitted sound path
    exact ⟨xs, run, same.symm ▸ ok⟩
  · rintro q ⟨es, path, ok⟩
    exact ⟨es, retain a admitted keep path, ok⟩

/-- For example, require every internal branch of a k-step loop body to continue.
    A zero width cannot authorize an empty path. -/
def oneOr (k : Nat) (allow : List (Edge S E R) → Prop) : Policy S E R :=
  { a with legal := fun e =>
    a.legal e ∨ ∃ xs, Spans a e xs ∧ xs.length = k ∧ allow xs }

theorem oneOr_exact (k : Nat) (allow : List (Edge S E R) → Prop) :
    Exact (source a) (source (oneOr a k allow)) := by
  refine equivalent a (oneOr a k allow).legal ?_ (fun _ ok => .inl ok)
  rintro e (ok | ⟨xs, span, _, _⟩)
  · exact ⟨[e], single a e ok⟩
  · exact ⟨xs, span⟩

end ZkEvm.Segments
