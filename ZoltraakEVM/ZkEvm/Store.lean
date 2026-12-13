import ZkEvm.Core

/-! The KV API is extensional. K may include a namespace and storage owner.
    Missing cells get their value from the initial function supplied by the application. -/
set_option autoImplicit false
namespace ZkEvm

namespace KV
variable {K V : Type}

inductive Op (K V : Type) where
  | read (key : K) (reply : V)
  | write (key : K) (value : V)
  deriving Repr, DecidableEq

abbrev Map (K V : Type) := K → V

def put [DecidableEq K] (m : Map K V) (key : K) (v : V) : Map K V :=
  fun k => if k = key then v else m k

def step [DecidableEq K] : Step (Map K V) (Op K V)
  | m, .read k v, m' => m k = v ∧ m' = m
  | m, .write k v, m' => m' = put m k v

@[simp] theorem same [DecidableEq K] (m : Map K V) (k : K) (v : V) :
    put m k v k = v := by simp [put]

theorem other [DecidableEq K] (m : Map K V) (k j : K) (v : V) (h : j ≠ k) :
    put m k v j = m j := by simp [put, h]

theorem undo [DecidableEq K] (m : Map K V) (k : K) (v : V) :
    put (put m k v) k (m k) = m := by
  funext j
  by_cases h : j = k <;> simp [put, h]
end KV

namespace Scope
variable {S E : Type}

inductive Cmd (E : Type) where
  | act (op : E)
  | save
  | release
  | restore
  deriving Repr, DecidableEq

structure State (S : Type) where
  now : S
  saved : List S := []

/-- The snapshot stack is ghost state. No full-state copy is implied. -/
def step (base : Step S E) : Step (State S) (Cmd E)
  | s, .act e, t => base s.now e t.now ∧ t.saved = s.saved
  | s, .save, t => t = ⟨s.now, s.now :: s.saved⟩
  | ⟨m, _ :: rest⟩, .release, t => t = ⟨m, rest⟩
  | ⟨_, m :: rest⟩, .restore, t => t = ⟨m, rest⟩
  | ⟨_, []⟩, .release, _ | ⟨_, []⟩, .restore, _ => False

/-- Require every marker to be closed, even if the final visible store agrees. -/
def accepts (base : Step S E) (start : S) (es : List (Cmd E)) (stop : S) : Prop :=
  Run (step base) ⟨start, []⟩ es ⟨stop, []⟩

/-- A child can commit arbitrarily many mutations. A later parent abort
    restores exactly the state before the parent was opened. -/
theorem nested (base : Step S E) (s a b : S) (tail : List S) (body : List (Cmd E))
    (inside : Run (step base) ⟨s, s :: tail⟩ body ⟨b, a :: s :: tail⟩) :
    Run (step base) ⟨s, tail⟩ ([.save] ++ body ++ [.release, .restore]) ⟨s, tail⟩ := by
  have last : Run (step base) ⟨b, a :: s :: tail⟩ [.release, .restore] ⟨s, tail⟩ :=
    Run.cons (t := ⟨b, s :: tail⟩) (by simp [step]) (Run.cons (t := ⟨s, tail⟩) (by simp [step]) (.nil _))
  exact Run.cons (t := ⟨s, s :: tail⟩) (by simp [step]) (inside.append last)
end Scope
end ZkEvm
