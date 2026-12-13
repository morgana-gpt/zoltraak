import ZkEvm.Store

/-! Context events couple control and effects. A caller cannot ask to release
    a checkpoint on an exceptional return, or supply a different continuation.
    K is a suspended continuation. E ranges over the whole rollback domain. -/
set_option autoImplicit false
namespace ZkEvm

inductive Exit where
  | success | reverted | fault
  deriving DecidableEq, Repr

def Exit.close {E : Type} : Exit → Scope.Cmd E
  | .success => .release
  | .reverted | .fault => .restore

namespace Context
variable {K E S : Type}

inductive Event (K E : Type) where
  | act (frame : Nat) (e : E)
  | enter (parent child : Nat) (saved : K)
  | leave (child parent : Nat) (resumed : K) (why : Exit)
  deriving Repr, DecidableEq

/-- Continuation identity is independent of the storage owner and the code address. -/
structure Control (K : Type) where
  active : Nat := 0
  fresh : Nat := 1
  stack : List (Nat × K) := []
  deriving Repr, DecidableEq

def move [DecidableEq K] (limit : Nat) (s : Control K) (e : Event K E) :
    Option (Control K) :=
  match e with
  | .act id _ => if id = s.active then some s else none
  | .enter p c k =>
    if s.active = p ∧ s.fresh = c ∧ s.stack.length < limit then
      some ⟨c, c + 1, (p, k) :: s.stack⟩
    else none
  | .leave c p k _ =>
    if s.active = c ∧ s.stack.head? = some (p,k) then
      some ⟨p, s.fresh, s.stack.tail⟩
    else none

def ctrl [DecidableEq K] (limit : Nat) : Step (Control K) (Event K E) :=
  fun s e t => move limit s e = some t

def closed (s : Control K) : Prop := s.active = 0 ∧ s.stack = []

def effect : Event K E → Scope.Cmd E
  | .act _ e => .act e
  | .enter .. => .save
  | .leave _ _ _ reason => reason.close

/-- The application owns the transaction prelude and settlement. This trace
    brackets just the root message. The outer save occurs after the prelude. -/
def bracket (es : List (Event K E)) (why : Exit) : List (Scope.Cmd E) :=
  [.save] ++ es.map effect ++ [why.close]

def validControl [DecidableEq K] (limit : Nat) (es : List (Event K E)) : Prop :=
  ∃ s, Run (ctrl limit) {} es s ∧ closed s

/-- A single ordered event drives both legs of the split. -/
def coupled [DecidableEq K] (limit : Nat) (base : Step S E) :
    Step (Control K × Scope.State S) (Event K E) :=
  fun s e t => ctrl limit s.1 e t.1 ∧ Scope.step base s.2 (effect e) t.2

theorem split [DecidableEq K] (limit : Nat) (base : Step S E)
    (a b : Control K) (x y : Scope.State S) (es : List (Event K E)) :
    Run (coupled limit base) (a, x) es (b, y) ↔
      Run (ctrl limit) a es b ∧ Run (Scope.step base) x (es.map effect) y := by
  induction es generalizing a x with
  | nil =>
    constructor
    · intro h; cases h; exact ⟨.nil _, .nil _⟩
    · rintro ⟨hc, hs⟩; cases hc; cases hs; exact .nil _
  | cons e es ih =>
    constructor
    · intro h
      cases h with
      | cons first tail =>
        obtain ⟨hc, hs⟩ := (ih _ _).mp tail
        exact ⟨.cons first.1 hc, .cons first.2 hs⟩
    · rintro ⟨hc, hs⟩
      cases hc with
      | cons c cs =>
        cases hs with
        | cons s ss =>
          exact Run.cons (t := (_, _)) ⟨c, s⟩ ((ih _ _).mpr ⟨cs, ss⟩)

/-- A lower representation can store suspended callers by depth. Stale cells
    need no clearing since each push overwrites the next slot before use. -/
structure Cursor where
  active : Nat := 0
  fresh : Nat := 1
  depth : Nat := 0
  deriving Repr, DecidableEq

abbrev Slot (K : Type) := Option (Nat × K)

def lower (limit : Nat) (s : Cursor) (e : Event K E) :
    Option (Cursor × List (KV.Op Nat (Slot K))) :=
  match e with
  | .act i _ => if s.active = i then some (s, []) else none
  | .enter p c k =>
    if s.active = p ∧ s.fresh = c ∧ s.depth < limit then
      some (⟨c, c+1, s.depth+1⟩, [.write s.depth (some (p,k))])
    else none
  | .leave c p k _ =>
    if s.active = c ∧ 0 < s.depth then
      some (⟨p, s.fresh, s.depth-1⟩, [.read (s.depth-1) (some (p,k))])
    else none

def indexed (limit : Nat) : Step (Cursor × KV.Map Nat (Slot K)) (Event K E) :=
  fun s e t => ∃ ops, lower limit s.1 e = some (t.1, ops) ∧ Run KV.step s.2 ops t.2

def rep (s : Control K) (t : Cursor × KV.Map Nat (Slot K)) : Prop :=
  t.1 = ⟨s.active, s.fresh, s.stack.length⟩ ∧
  ∀ i, i < s.stack.length → t.2 i = s.stack.reverse[i]?

/-- The contract for continuation placement, proved in ContextProof. -/
def IndexedCorrect (K E : Type) [DecidableEq K] (limit : Nat) : Prop :=
  Simulation (E := Event K E) (ctrl limit) (indexed limit) rep

end Context
end ZkEvm
