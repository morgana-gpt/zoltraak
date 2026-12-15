import ZkEvm.EVM.Fixed.Scan

/-! The exceptional full storage count is a depth-first fold. Each
iteration visits one node. A stack item is an inline child or digest.
There are at most fifteen parked siblings per radix level. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots

structure Count where
  pending : List (Nat × Item) := []
  leaves : Nat := 0

def Count.fits (s : Count) : Prop :=
  s.pending.length ≤ 1 + 15 * 64 ∧ ∀ pair ∈ s.pending, pair.1 ≤ 64 ∧ pair.2.validChild

def Count.expand (state : Count) (depth : Nat) : Node → Proof Count
  | .empty => pure state
  | .leaf suffix _ => do
    check (suffix.length == depth)
    return {state with leaves := state.leaves + 1}
  | .extension path child => do
    check (!path.isEmpty && path.length < depth)
    return {state with pending := (depth - path.length, child) :: state.pending}
  | .branch children => do
    check (depth > 0)
    let live := children.filter (· != .data [])
    return {state with pending := (live.map (fun ref => (depth - 1, ref))) ++ state.pending}

def Count.start (root : Word) (owner : Address) : Proof Count := do
  let data ← openAccount K root owner
  expand {} 64 (← openRoot K (baseRoot K data))

def Count.next (state : Count) : Proof Count := do
  let (depth, child) :: rest := state.pending | .reject
  expand {state with pending := rest} depth (← openChild child)

/-- The size bound is part of the ticket type, including for arbitrary
witnesses. There is no bound on the number of steps in this traversal. -/
abbrev Counter := {state : Count // state.fits}

inductive Counted (evidence : List Bytes) : Count → Nat → Prop
  | finish {s} : s.pending = [] → Counted evidence s s.leaves
  | step {s t n} : s.pending ≠ [] → Checked K evidence s.next t →
      Counted evidence t n → Counted evidence s n

theorem Counted.agree {s n m left right}
    (first : Counted left s n) (second : Counted right s m)
    (clean : ¬ Clash K left right) : n = m := by
  induction first with
  | finish done =>
    cases second with
    | finish => rfl
    | step pending => exact (pending done).elim
  | step pending ran _ smaller =>
    cases second with
    | finish done => exact (pending done).elim
    | step _ ran' tail =>
      obtain rfl := Checked.agree ran ran' clean
      exact smaller tail

def CountRead (tx : Input) (evidence : List Bytes) (owner : Address) (value : Value) : Prop :=
  ∃ s n, Checked K evidence (Count.start tx.initialRoot owner) s ∧
    Counted evidence s n ∧ value = .state (.count n)

theorem CountRead.agree {tx owner a b left right}
    (first : CountRead tx left owner a) (second : CountRead tx right owner b)
    (clean : ¬Clash K left right) : a = b := by
  obtain ⟨_, _, ran, counted, rfl⟩ := first
  obtain ⟨_, _, ran', counted', rfl⟩ := second
  obtain rfl := Checked.agree ran ran' clean
  rw [counted.agree counted' clean]

end ZkEvm.EVM.Fixed
