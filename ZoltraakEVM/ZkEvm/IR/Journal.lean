import ZkEvm.IR.Stack

/-! A restore is a top-window pop. The marker determines the exact window
length. The popped pairs determine every inverse write in order. -/
set_option autoImplicit false
namespace ZkEvm.IR.Log
open KV
variable {K V : Type}

structure Batch (K V : Type) where
  map : List (Op K V) := []
  undo : List (Stack.Op (K × V)) := []
  cuts : List (Stack.Op Nat) := []

abbrev Cmd (K V : Type) := Scope.Cmd (Op K V)

def inverse (x : K × V) : Op K V := .write x.1 x.2

/-- Advice is restricted to scalar heights, old values and popped records.
No snapshot or private stack state is an input to this relation. -/
inductive Issue : Cmd K V → Batch K V → Prop
  | read (k v) : Issue (.act (.read k v)) {map := [.read k v]}
  | bare (k v) : Issue (.act (.write k v)) {map := [.write k v], cuts := [.height 0]}
  | write (k v old d) : Issue (.act (.write k v))
      ⟨[.read k old,.write k v],[.replace [] [(k,old)]],[.height (d+1)]⟩
  | save (h) : Issue .save ⟨[],[.height h],[.replace [] [h]]⟩
  | release (mark d) : Issue .release
      ⟨[],if d = 0 then [.reset] else [],[.replace [mark] [],.height d]⟩
  | restore (mark : Nat) (xs : List (K × V)) : Issue .restore
      ⟨xs.map inverse,[.replace xs [],.height mark],[.replace [mark] []]⟩

def Replay (b : Journal.Book K V) (x : Batch K V) (t : Journal.Book K V) : Prop :=
  Run Stack.step b.undo x.undo t.undo ∧ Run Stack.step b.cuts x.cuts t.cuts

theorem empty {A : Type} {s t : List A} : Run Stack.step s [] t ↔ t = s := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

theorem head {A : Type} {s t : List A} {x xs} :
    Run Stack.step s (x :: xs) t ↔ ∃ m, Stack.step s x m ∧ Run Stack.step m xs t := by
  constructor
  · intro h; cases h with | cons h r => exact ⟨_,h,r⟩
  · rintro ⟨_,h,r⟩; exact .cons h r

theorem decode {e : Cmd K V} {x : Batch K V} {b t}
    (localOk : Issue e x) (replay : Replay b x t) : History.undo b e x.map t := by
  rcases b with ⟨u,c⟩
  rcases t with ⟨v,d⟩
  cases localOk with
  | read =>
    simp [Replay,empty] at replay
    obtain ⟨rfl,rfl⟩ := replay
    exact ⟨none,rfl⟩
  | bare =>
    simp [Replay,head,empty,Stack.step] at replay
    obtain ⟨rfl,rfl,rfl⟩ := replay
    exact ⟨none,rfl⟩
  | write k w old depth =>
    simp [Replay,head,empty,Stack.step] at replay
    obtain ⟨rfl,len,rfl⟩ := replay
    cases d with
    | nil => contradiction
    | cons => exact ⟨some old,rfl⟩
  | save h =>
    simp [Replay,head,empty,Stack.step] at replay
    obtain ⟨⟨rfl,rfl⟩,rfl⟩ := replay
    exact ⟨none,rfl⟩
  | release mark depth =>
    cases depth <;> simp [Replay,head,empty,Stack.step] at replay
    all_goals
      obtain ⟨rfl,rfl,len⟩ := replay
      cases d <;> simp_all [History.undo,Journal.expand]
  | restore mark xs =>
    simp [Replay,head,empty,Stack.step] at replay
    obtain ⟨⟨rfl,rfl⟩,rfl⟩ := replay
    refine ⟨none,?_⟩
    simp [Journal.expand,inverse]

theorem encode {e : Cmd K V} {ops b t} (h : History.undo b e ops t) :
    ∃ x, Issue e x ∧ Replay b x t ∧ x.map = ops := by
  obtain ⟨hint,h⟩ := h
  rcases b with ⟨u,c⟩
  cases e with
  | act op =>
    cases op with
    | read k w =>
      cases h
      exact ⟨_,.read k w,⟨.nil _,.nil _⟩,rfl⟩
    | write k w =>
      cases c with
      | nil =>
        cases h
        exact ⟨_,.bare k w,⟨.nil _,.cons ⟨rfl,rfl⟩ (.nil _)⟩,rfl⟩
      | cons m cs =>
        cases hint with
        | none => contradiction
        | some old =>
          cases h
          exact ⟨_,.write k w old cs.length,
            ⟨.cons ⟨u,rfl,rfl⟩ (.nil _),.cons ⟨rfl,rfl⟩ (.nil _)⟩,rfl⟩
  | save =>
    cases h
    exact ⟨_,.save u.length,⟨.cons ⟨rfl,rfl⟩ (.nil _),.cons ⟨c,rfl,rfl⟩ (.nil _)⟩,rfl⟩
  | release =>
    cases c with
    | nil => contradiction
    | cons mark rest =>
      cases h
      refine ⟨_,.release mark rest.length,⟨?_,.cons ⟨rest,rfl,rfl⟩
        (.cons ⟨rfl,rfl⟩ (.nil _))⟩,rfl⟩
      cases rest
      · exact .cons rfl (.nil _)
      · exact .nil _
  | restore =>
    cases c with
    | nil => contradiction
    | cons mark rest =>
      simp only [Journal.expand] at h
      by_cases bad : mark > u.length
      · simp [bad] at h
      simp [bad] at h
      obtain ⟨rfl,rfl⟩ := h
      refine ⟨_,.restore mark (u.take (u.length-mark)),⟨.cons
        ⟨u.drop (u.length-mark),(List.take_append_drop _ _).symm,rfl⟩
        (.cons ⟨?_,rfl⟩ (.nil _)),.cons ⟨rest,rfl,rfl⟩ (.nil _)⟩,by simp; rfl⟩
      simp; omega

/-- Concatenate the three projections of the very same issued batches. -/
inductive Lower : List (Cmd K V) → Batch K V → Prop
  | nil : Lower [] {}
  | cons {e es x y} : Issue e x → Lower es y →
      Lower (e :: es) ⟨x.map ++ y.map,x.undo ++ y.undo,x.cuts ++ y.cuts⟩

theorem history {es : List (Cmd K V)} {b t ops} :
    History.Emits History.undo b es ops t ↔
      ∃ x, Lower es x ∧ Replay b x t ∧ x.map = ops := by
  constructor
  · intro run
    induction run with
    | nil => exact ⟨_,.nil,⟨.nil _,.nil _⟩,rfl⟩
    | cons first _ ih =>
      obtain ⟨x,issue,⟨u,c⟩,rfl⟩ := encode first
      obtain ⟨y,tail,⟨v,d⟩,rfl⟩ := ih
      exact ⟨_,.cons issue tail,⟨u.append v,c.append d⟩,rfl⟩
  · rintro ⟨x,low,replay,rfl⟩
    induction low generalizing b with
    | nil =>
      rcases b with ⟨u,c⟩
      rcases t with ⟨v,d⟩
      simp [Replay,empty] at replay
      obtain ⟨rfl,rfl⟩ := replay
      exact .nil _
    | @cons e es x y first _ ih =>
      obtain ⟨u,a,r⟩ := Run.splitAt x.undo y.undo replay.1
      obtain ⟨c,d,s⟩ := Run.splitAt x.cuts y.cuts replay.2
      exact .cons (decode (t := ⟨u,c⟩) first ⟨a,d⟩) (ih ⟨r,s⟩)

/-- Empty marker stack at exit is authenticated by a final height request. -/
theorem correct [DecidableEq K] (start stop : Map K V) (es : List (Cmd K V)) :
    Scope.accepts KV.step start es stop ↔
    ∃ x, Lower es x ∧ Run KV.step start x.map stop ∧
      (∃ u, Run Stack.step [] x.undo u) ∧
      (∃ c, Run Stack.step [] (x.cuts ++ [.height 0]) c) := by
  have law := History.journal_correct (K := K) (V := V) (check := Run KV.step)
    (fun _ _ _ => Iff.rfl) start es (fun t => t = stop)
  simp only [exists_eq_right] at law
  rw [law]
  constructor
  · rintro ⟨b,ops,_,run,closed,valid,rfl⟩
    obtain ⟨x,low,⟨u,c⟩,rfl⟩ := history.mp run
    exact ⟨x,low,valid,⟨_,u⟩,⟨_,c.append (.cons ⟨by simp [closed],rfl⟩ (.nil _))⟩⟩
  · rintro ⟨x,low,valid,⟨u,hu⟩,⟨c,hc⟩⟩
    obtain ⟨cs,pre,last⟩ := Run.splitAt x.cuts [.height 0] hc
    have zero : cs = [] := by simpa [head,empty,Stack.step] using
      (show ∃ t, Run Stack.step cs [.height 0] t from ⟨_,last⟩)
    exact ⟨⟨u,cs⟩,_,_,history.mpr ⟨x,low,⟨hu,pre⟩,rfl⟩,zero,valid,rfl⟩

end ZkEvm.IR.Log
