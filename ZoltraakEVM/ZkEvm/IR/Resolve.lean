import ZkEvm.IR.Context

/-! Honest frame assignment. Only the generator keeps this list of parents.
The lower checker accepts arbitrary advice subject to 'controlCode'. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context
variable {S E : Type}

def name (a : Control S) : Command S E → Event S E
  | .act e => .act a.active e
  | .enter s => .enter a.active a.fresh s
  | .leave s why => .leave a.active (a.stack.head?.map Prod.fst |>.getD 0) s why

variable [DecidableEq S]

def resolve (limit : Nat) (a : Control S) : List (Command S E) → Option (List (Event S E))
  | [] => if a.active = 0 ∧ a.stack = [] then some [] else none
  | cmd :: cmds => do
    let e := name a cmd
    let b ← move limit a e
    let rest ← resolve limit b cmds
    return e :: rest

private theorem name_unique {limit : Nat} {a b : Control S} {e : Event S E}
    (h : ctrl limit a e b) : name a (erase e) = e := by
  cases e <;> simp [ctrl,move] at h
  · simp [name,erase,h.1]
  · simp [name,erase,h.1.1,h.1.2.1]
  · simp [name,erase,h.1.1,h.1.2]

theorem resolve_iff (limit : Nat) (a : Control S) (cmds : List (Command S E))
    (es : List (Event S E)) :
    resolve limit a cmds = some es ↔
      es.map erase = cmds ∧ ∃ t, Run (ctrl limit) a es t ∧ closed t := by
  induction cmds generalizing a es with
  | nil =>
    cases es with
    | nil =>
      simp only [resolve, List.map_nil,true_and]
      constructor
      · intro h; split at h
        · exact ⟨_,.nil _,by unfold closed; assumption⟩
        · contradiction
      · rintro ⟨_,path,done⟩; cases path; exact ite_eq_left done
    | cons => simp only [resolve,List.map_cons,List.cons_ne_nil,false_and]; split <;> simp
  | cons cmd cmds ih =>
    simp only [resolve,bind,pure,Option.bind_eq_some_iff,Option.some.injEq]
    constructor
    · rintro ⟨b,first,tail,ok,rfl⟩
      obtain ⟨eq,t,run,last⟩ := (ih b tail).mp ok
      exact ⟨by simp [eq]; cases cmd <;> rfl,t,.cons first run,last⟩
    · rintro ⟨eq,t,path,last⟩
      cases path with
      | nil => contradiction
      | @cons _ e b tail _ first rest =>
        obtain ⟨rfl,rfl⟩ := List.cons.inj eq
        rw [name_unique first]
        exact ⟨b,first,tail,(ih b tail).mpr ⟨rfl,t,rest,last⟩,rfl⟩

variable {H D C K V : Type} [DecidableEq H] [DecidableEq D] [DecidableEq K]

/-- Deterministically construct IR3 from an implicit trace. Invalid control
(stale returns, unclosed frames or depth overflow) fails before replay. -/
def generate (p : IR4 H D C K V) : Option Bundle :=
  (resolve p.boundary.limit {} p.commands).map (lower43 p)

theorem generate_iff (p : IR4 H D C K V) :
    p.accepts ↔ ∃ b, generate p = some b ∧ b.ok := by
  constructor
  · rintro ⟨es,h⟩
    have eq := (resolve_iff p.boundary.limit {} p.commands es).mpr ⟨h.1,h.2.1⟩
    exact ⟨_,by unfold generate; rw [eq]; rfl,(lower43_iff p es).mp h⟩
  · rintro ⟨b,generated,ok⟩
    obtain ⟨es,_,rfl⟩ := Option.map_eq_some_iff.mp generated
    exact ⟨es,(lower43_iff p es).mpr ok⟩

end ZkEvm.IR
