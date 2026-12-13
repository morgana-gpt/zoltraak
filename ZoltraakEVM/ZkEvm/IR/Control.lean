import ZkEvm.IR.Levels

/-! Resolve implicit local names to frame IDs. The lower checker carries
only the active and fresh IDs and depth. A private Stacklet authenticates
the whole return record, including the suspended hot state. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context

inductive Command (S E : Type) where
  | act (request : E)
  | enter (saved : S)
  | leave (saved : S) (why : Exit)

variable {S E : Type}

def erase : Event S E → Command S E
  | .act _ e => .act e
  | .enter _ _ s => .enter s
  | .leave _ _ s why => .leave s why

def calls : Event S E → List (Stack.Op (Nat × S))
  | .act .. => []
  | .enter p _ k => [.replace [] [(p,k)]]
  | .leave _ p k _ => [.replace [(p,k)] []]

def cursor (c : Control S) : Cursor := ⟨c.active,c.fresh,c.stack.length⟩

def route (limit : Nat) : Step Cursor (Event S E)
  | a,.act f _,b => a.active = f ∧ b = a
  | a,.enter p f _,b => a.active = p ∧ a.fresh = f ∧ a.depth < limit ∧
      b = ⟨f,f+1,a.depth+1⟩
  | a,.leave f p _ _,b => a.active = f ∧ 0 < a.depth ∧ b = ⟨p,a.fresh,a.depth-1⟩

variable [DecidableEq S] {limit : Nat}

private theorem splitStep (a : Control S) (e : Event S E) (b : Cursor) (l : List (Nat × S)) :
    route limit (cursor a) e b ∧ Run Stack.step a.stack (calls e) l ↔
    ∃ t, ctrl limit a e t ∧ cursor t = b ∧ t.stack = l := by
  rcases a with ⟨active,fresh,stack⟩
  cases e with
  | act =>
    simp [route,cursor,calls,Log.empty,ctrl,move]
    grind
  | enter =>
    simp [route,cursor,calls,Log.head,Log.empty,Stack.step,ctrl,move]
    grind
  | leave =>
    cases stack <;> simp [route,cursor,calls,Log.head,Log.empty,Stack.step,ctrl,move]
    grind

theorem splitRun (a : Control S) (es : List (Event S E)) (b : Cursor) (l : List (Nat × S)) :
    Run (route limit) (cursor a) es b ∧ Run Stack.step a.stack (es.flatMap calls) l ↔
    ∃ t, Run (ctrl limit) a es t ∧ cursor t = b ∧ t.stack = l := by
  induction es generalizing a with
  | nil =>
    constructor
    · rintro ⟨h,k⟩; cases h; cases k; exact ⟨_,.nil _,rfl,rfl⟩
    · rintro ⟨_,h,rfl,rfl⟩; cases h; exact ⟨.nil _,.nil _⟩
  | cons e es ih =>
    rw [List.flatMap_cons]
    constructor
    · rintro ⟨path,run⟩
      cases path with
      | cons first tail =>
        obtain ⟨mid,x,y⟩ := Run.splitAt (calls e) (es.flatMap calls) run
        obtain ⟨m,one,rfl,rfl⟩ := (splitStep a e _ mid).mp ⟨first,x⟩
        obtain ⟨t,rest,eq,endpt⟩ := (ih m).mp ⟨tail,y⟩
        exact ⟨t,.cons one rest,eq,endpt⟩
    · rintro ⟨t,path,eq,last⟩
      cases path with
      | cons first tail =>
        obtain ⟨head,x⟩ := (splitStep a e _ _).mpr ⟨_,first,rfl,rfl⟩
        obtain ⟨rest,y⟩ := (ih _).mpr ⟨t,tail,eq,last⟩
        exact ⟨.cons head rest,x.append y⟩

def controlCode (limit : Nat) (es : List (Event S E)) : IR3 (StackToken (Nat × S)) :=
  .choose (fun t => Run (route limit) {} es t ∧ t.active = 0 ∧ t.depth = 0)
    fun _ => .stack (by decide) (es.flatMap calls)

theorem control_iff (limit : Nat) (es : List (Event S E)) :
    validControl limit es ↔ holds (controlCode limit es) := by
  constructor
  · rintro ⟨s,path,active,empty⟩
    obtain ⟨x,y⟩ := (splitRun {} es _ _).mpr ⟨s,path,rfl,rfl⟩
    exact ⟨_,⟨x,active,by simp [cursor,empty]⟩,_,y⟩
  · rintro ⟨t,⟨x,active,depth⟩,l,y⟩
    obtain ⟨s,path,rfl,_⟩ := (splitRun {} es t l).mp ⟨x,y⟩
    exact ⟨s,path,active,List.length_eq_zero_iff.mp depth⟩

end ZkEvm.IR
