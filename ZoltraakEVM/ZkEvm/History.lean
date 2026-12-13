import ZkEvm.Reference
import ZkEvm.Replace
import ZkEvm.JournalProof
import ZkEvm.ContextProof

/-! Move from one expansion per command to a single, ordered memory history.
    Each manager keeps its private state. Only the emitted requests are visible
    to the offline KV checker. -/
set_option autoImplicit false
namespace ZkEvm.History
open KV

variable {D E A U M : Type}

/-- One external request may issue any finite sequence of primitive accesses. -/
abbrev Emit (D E A : Type) := D → E → List A → D → Prop

inductive Emits (emit : Emit D E A) : D → List E → List A → D → Prop
  | nil (s) : Emits emit s [] [] s
  | cons {s e xs t es ys u} : emit s e xs t → Emits emit t es ys u →
      Emits emit s (e :: es) (xs ++ ys) u

/-- Splitting and concatenating primitive runs is valid for nondeterministic
    machines, including a rollback with no writes or many repeated keys. -/
theorem collect (high : Step U E) (base : Step M A) (emit : Emit D E A)
    (parts : U → D × M)
    (injective : ∀ a b, parts a = parts b → a = b)
    (assemble : ∀ d m, ∃ u, parts u = (d,m))
    (expand : ∀ s e t, high s e t ↔
      ∃ xs, emit (parts s).1 e xs (parts t).1 ∧ Run base (parts s).2 xs (parts t).2)
    (s : U) (es : List E) (t : U) :
    Run high s es t ↔ ∃ xs, Emits emit (parts s).1 es xs (parts t).1 ∧
                              Run base (parts s).2 xs (parts t).2 := by
  constructor
  · intro h
    induction h with
    | nil => exact ⟨[], .nil _, .nil _⟩
    | cons first _ ih =>
      obtain ⟨_, a, b⟩ := (expand _ _ _).mp first
      obtain ⟨_, c, d⟩ := ih
      exact ⟨_, .cons a c, b.append d⟩
  · induction es generalizing s with
    | nil =>
      rintro ⟨xs, out, run⟩
      have ends {d d' : D} {ops} (h : Emits emit d [] ops d') : d = d' ∧ ops = [] := by
        cases h; exact ⟨rfl,rfl⟩
      obtain ⟨same, rfl⟩ := ends out
      have noOps {m m'} (h : Run base m [] m') : m = m' := by cases h; rfl
      have eq := injective s t (Prod.ext same (noOps run))
      subst t
      exact .nil _
    | cons e es ih =>
      rintro ⟨ops, out, run⟩
      have head {a b : D} {xs} (h : Emits emit a (e :: es) xs b) :
          ∃ x y mid, xs = x ++ y ∧ emit a e x mid ∧ Emits emit mid es y b := by
        cases h with | cons h t => exact ⟨_, _, _, rfl, h, t⟩
      obtain ⟨x,y,d,rfl,h,k⟩ := head out
      obtain ⟨m,left,right⟩ := Run.splitAt x y run
      obtain ⟨u,eq⟩ := assemble d m
      apply Run.cons (t := u)
      · apply (expand s e u).mpr
        rw [eq]; exact ⟨x,h,left⟩
      · apply ih
        rw [eq]; exact ⟨y,k,right⟩

variable {K V C S R : Type}

abbrev Memory (K V : Type) := Map K V → List (Op K V) → Map K V → Prop

def faithful [DecidableEq K] (check : Memory K V) : Prop :=
  ∀ a xs b, Run KV.step a xs b ↔ check a xs b

def undo : Emit (Journal.Book K V) (Scope.Cmd (Op K V)) (Op K V) :=
  fun s e xs t => ∃ advice, Journal.expand s e advice = some (xs,t)

def calls (limit : Nat) : Emit Context.Cursor (Context.Event C E) (Op Nat (Context.Slot C)) :=
  fun s e xs t => Context.lower limit s e = some (t,xs)

def journal (check : Memory K V) (m : Map K V) (ops : List (Scope.Cmd (Op K V)))
    (post : Map K V → Prop) : Prop :=
  ∃ b xs t, Emits undo {} ops xs b ∧ b.cuts = [] ∧ check m xs t ∧ post t

def callers (check : Memory Nat (Context.Slot C)) (limit : Nat)
    (es : List (Context.Event C E)) : Prop :=
  ∃ c xs t, Emits (calls limit) {} es xs c ∧ c.active = 0 ∧ c.depth = 0 ∧
    check (fun _ => none) xs t

theorem journal_correct [DecidableEq K] {check : Memory K V} (law : faithful check)
    (m : Map K V) (ops : List (Scope.Cmd (Op K V))) (post : Map K V → Prop) :
    (∃ t, Scope.accepts KV.step m ops t ∧ post t) ↔ journal check m ops post := by
  rw [Journal.service (Journal.correct K V)]
  have combine := collect (Journal.step KV.step) KV.step undo Prod.swap
    (fun a b eq => by simpa using congrArg Prod.swap eq)
    (fun d u => ⟨(u,d),rfl⟩)
    (fun _ _ _ => by
      constructor
      · rintro ⟨hint, xs, code, run⟩; exact ⟨xs, ⟨hint, code⟩, run⟩
      · rintro ⟨xs, ⟨hint, code⟩, run⟩; exact ⟨hint, xs, code, run⟩)
    (m,{}) ops
  constructor
  · rintro ⟨⟨t,b⟩, run, empty, ok⟩
    obtain ⟨xs, out, mem⟩ := (combine _).mp run
    exact ⟨b,xs,t,out,empty,(law _ _ _).mp mem,ok⟩
  · rintro ⟨b,xs,t,out,empty,mem,ok⟩
    exact ⟨(t,b),(combine _).mpr ⟨xs,out,(law _ _ _).mpr mem⟩,empty,ok⟩

theorem callers_correct [DecidableEq C] {check : Memory Nat (Context.Slot C)}
    (law : faithful check) (limit : Nat) (es : List (Context.Event C E)) :
    Context.validControl limit es ↔ callers check limit es := by
  rw [Context.indexedService limit (Context.indexedCorrect C E limit)]
  have combine := collect (Context.indexed limit) KV.step (calls limit) id
    (fun _ _ eq => eq) (fun d u => ⟨(d,u),rfl⟩) (fun _ _ _ => Iff.rfl)
    ({},fun _ => none) es
  constructor
  · rintro ⟨⟨c,t⟩,run,active,depth⟩
    obtain ⟨xs,out,mem⟩ := (combine _).mp run
    exact ⟨c,xs,t,out,active,depth,(law _ _ _).mp mem⟩
  · rintro ⟨c,xs,t,out,active,depth,mem⟩
    exact ⟨(c,t),(combine _).mpr ⟨xs,out,(law _ _ _).mpr mem⟩,active,depth⟩

def services (b : Context.Boundary S R (Map K V)) (stack : Memory Nat (Context.Slot C))
    (store : Memory K V) : Service S (Context.Event C (Op K V)) R :=
  Context.link (callers stack b.limit)
    (fun q ops => journal store (b.initial q) ops (b.final q)) b.outcome

theorem services_correct [DecidableEq K] [DecidableEq C] (b : Context.Boundary S R (Map K V))
    {stack : Memory Nat (Context.Slot C)} {store : Memory K V}
    (frames : faithful stack) (kv : faithful store)
    (q : Claim S R) (es : List (Context.Event C (Op K V))) :
    Context.services b KV.step q es ↔ services b stack store q es :=
  Context.linkCorrect b KV.step _ _ (callers_correct frames b.limit)
    (fun q ops => journal_correct kv (b.initial q) ops (b.final q)) q es

end ZkEvm.History
