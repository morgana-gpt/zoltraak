import ZkEvm.Core

/-! The KV API is extensional. Key may include a namespace and storage owner.
    Missing cells get their value from the initial function supplied by the application. -/
set_option autoImplicit false
namespace ZkEvm

namespace KV
variable {Key Value : Type}

inductive Op (Key Value : Type) where
  | read (key : Key) (reply : Value)
  | write (key : Key) (value : Value)
  | exchange (key : Key) (expected replacement : Value)
  deriving Repr, DecidableEq

abbrev Map (Key Value : Type) := Key → Value

def put [DecidableEq Key] (store : Map Key Value) (key : Key) (value : Value) : Map Key Value :=
  fun query => if query = key then value else store query

def step [DecidableEq Key] : Step (Map Key Value) (Op Key Value)
  | store, .read key value, updatedStore => store key = value ∧ updatedStore = store
  | store, .write key value, updatedStore => updatedStore = put store key value
  | store, .exchange key expected replacement, updatedStore =>
    store key = expected ∧ updatedStore = put store key replacement

@[simp] theorem same [DecidableEq Key] (store : Map Key Value) (key : Key) (value : Value) :
    put store key value key = value := by simp [put]

theorem other [DecidableEq Key] (store : Map Key Value) (key otherKey : Key) (value : Value) (distinct : otherKey ≠ key) :
    put store key value otherKey = store otherKey := by simp [put, distinct]

theorem undo [DecidableEq Key] (store : Map Key Value) (key : Key) (value : Value) :
    put (put store key value) key (store key) = store := by
  funext otherKey
  by_cases distinct : otherKey = key <;> simp [put, distinct]
end KV

namespace Scope
variable {StateType Effect : Type}

inductive Cmd (Effect : Type) where
  | act (op : Effect)
  | save
  | release
  | restore
  deriving Repr, DecidableEq

structure State (StateType : Type) where
  now : StateType
  saved : List StateType := []

/-- The snapshot stack is ghost state. No full-state copy is implied. -/
def step (base : Step StateType Effect) : Step (State StateType) (Cmd Effect)
  | state, .act effect, nextState => base state.now effect nextState.now ∧ nextState.saved = state.saved
  | state, .save, nextState => nextState = ⟨state.now, state.now :: state.saved⟩
  | ⟨store, _ :: outerSnapshots⟩, .release, nextState => nextState = ⟨store, outerSnapshots⟩
  | ⟨_, store :: outerSnapshots⟩, .restore, nextState => nextState = ⟨store, outerSnapshots⟩
  | ⟨_, []⟩, .release, _ | ⟨_, []⟩, .restore, _ => False

/-- Require every marker to be closed, even if the final visible store agrees. -/
def accepts (base : Step StateType Effect) (start : StateType) (commands : List (Cmd Effect)) (stop : StateType) : Prop :=
  Run (step base) ⟨start, []⟩ commands ⟨stop, []⟩

/-- A child can commit arbitrarily many mutations. A later parent abort
    restores exactly the state before the parent was opened. -/
theorem nested (base : Step StateType Effect) (parentEntry childEntry childExit : StateType) (tail : List StateType) (body : List (Cmd Effect))
    (inside : Run (step base) ⟨parentEntry, parentEntry :: tail⟩ body ⟨childExit, childEntry :: parentEntry :: tail⟩) :
    Run (step base) ⟨parentEntry, tail⟩ ([.save] ++ body ++ [.release, .restore]) ⟨parentEntry, tail⟩ := by
  have last : Run (step base) ⟨childExit, childEntry :: parentEntry :: tail⟩ [.release, .restore] ⟨parentEntry, tail⟩ :=
    Run.cons (t := ⟨childExit, parentEntry :: tail⟩) (by simp [step]) (Run.cons (t := ⟨parentEntry, tail⟩) (by simp [step]) (.nil _))
  exact Run.cons (t := ⟨parentEntry, parentEntry :: tail⟩) (by simp [step]) (inside.append last)
end Scope
end ZkEvm
