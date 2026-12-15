import ZkEvm.Lowering.Protocol
import ZkEvm.IR.Cost

/-! Declared, whole-program resources. A numbered packet contains the ordered
ports of one visit. All projections use the same visit and port order. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Declared

variable {Value Boundary : Type}

structure Cell (Value : Type) where
  initial : Value
  finalValue : Value

structure Ramlet (Value : Type) where
  id : Nat
  cells : List (Cell Value)

structure Entry (Value : Type) extends Cell Value where
  key : Nat

structure Declarations (Value : Type) where
  ramlets : List (Ramlet Value)
  keys : List (Entry Value)

/-- The namespace decoder belongs to the application, never the prover. -/
inductive Kind where
  | immutable
  | ordinary
  | persistent
  | transient
  | auxiliary
  deriving DecidableEq

def Kind.rollback : Kind → Bool
  | .persistent | .transient | .auxiliary => true
  | .immutable | .ordinary => false

structure Policy (Boundary Value : Type) where
  kind : Nat → Kind
  zero : Value
  authenticate : Boundary → List (Entry Value) → Prop
  bind : Boundary → Declarations Value → Prop

def Policy.valid (policy : Policy Boundary Value) (boundary : Boundary)
    (declarations : Declarations Value) : Prop :=
  declarations.ramlets.Pairwise (fun left right => left.id < right.id) ∧
  declarations.keys.Pairwise (fun left right => left.key < right.key) ∧
  (∀ entry ∈ declarations.keys, policy.kind entry.key = .transient → entry.initial = policy.zero) ∧
  policy.authenticate boundary (declarations.keys.filter fun entry => policy.kind entry.key == .persistent) ∧
  policy.bind boundary declarations

abbrev Address := Nat × Nat

inductive Command (Value : Type) where
  | ram (access : KV.Op Address Value)
  | kv (access : KV.Op Nat Value)
  | checkpoint
  | commit
  | revert

abbrev Trace (Value : Type) := List (List (Command Value))

def keyOf {Key : Type} : KV.Op Key Value → Key
  | .read key _ | .write key _ | .exchange key _ _ => key

def allowed (policy : Policy Boundary Value) (declarations : Declarations Value) :
    Command Value → Prop
  | .ram access => ∃ ramlet ∈ declarations.ramlets,
      ramlet.id = (keyOf access).1 ∧ (keyOf access).2 < ramlet.cells.length
  | .kv access => (∃ entry ∈ declarations.keys, entry.key = keyOf access) ∧
      match access with
      | .read .. => True
      | .write key _ | .exchange key _ _ => policy.kind key ≠ .immutable
  | _ => True

def ramAccess : Command Value → Option (KV.Op Address Value)
  | .ram access => some access
  | _ => none

def ordinaryAccess (kind : Nat → Kind) : Command Value → Option (KV.Op Nat Value)
  | .kv access => if (kind (keyOf access)).rollback then none else some access
  | _ => none

def scopedAccess (kind : Nat → Kind) : Command Value → Option (IR.Log.Cmd Nat Value)
  | .kv access => if (kind (keyOf access)).rollback then some (.act access) else none
  | .checkpoint => some .save
  | .commit => some .release
  | .revert => some .restore
  | .ram _ => none

/-- Values at undeclared addresses are irrelevant because every access is checked. -/
structure State (Value : Type) where
  ram : KV.Map Address Value
  ordinary : KV.Map Nat Value
  transactional : KV.Map Nat Value

def matchesCells (kind : Nat → Kind) (declarations : Declarations Value)
    (select : Cell Value → Value) (state : State Value) : Prop :=
  (∀ ramlet ∈ declarations.ramlets, ∀ index cell, ramlet.cells[index]? = some cell →
    state.ram (ramlet.id, index) = select cell) ∧
  (∀ entry ∈ declarations.keys,
    (if (kind entry.key).rollback then state.transactional else state.ordinary) entry.key =
      select entry.toCell)

abbrev Check (Value : Type) :=
  KV.Map Nat Value → List (IR.Log.Cmd Nat Value) → KV.Map Nat Value → Prop

def snapshots : Check Value := Scope.accepts KV.step

/-- Two private indexed memories store the undo records and saved heights.
The last height check rejects a trace with an open checkpoint. -/
def journal : Check Value := fun initial commands finalMap =>
  ∃ batch, IR.Log.Lower commands batch ∧ Run KV.step initial batch.map finalMap ∧
    IR.Stack.check batch.undo ∧ IR.Stack.check (batch.cuts ++ [.height 0])

theorem journal_eq : @journal Value = snapshots := by
  funext initial commands finalMap
  apply propext
  unfold snapshots journal
  rw [IR.Log.correct]
  simp only [IR.Stack.correct]

/-- Flatten in timestamp order (visit index, port index) before projecting.
Checkpoints affect all rollbackable namespaces together and never RAM. -/
def accepts (policy : Policy Boundary Value) (check : Check Value) (boundary : Boundary)
    (declarations : Declarations Value) (trace : Trace Value) : Prop :=
  policy.valid boundary declarations ∧
  (∀ command ∈ trace.flatten, allowed policy declarations command) ∧
  ∃ initial finalState,
    matchesCells policy.kind declarations Cell.initial initial ∧
    matchesCells policy.kind declarations Cell.finalValue finalState ∧
    Run KV.step initial.ram (trace.flatten.filterMap ramAccess) finalState.ram ∧
    Run KV.step initial.ordinary (trace.flatten.filterMap (ordinaryAccess policy.kind)) finalState.ordinary ∧
    check initial.transactional (trace.flatten.filterMap (scopedAccess policy.kind)) finalState.transactional

abbrev Message (Boundary Value : Type) :=
  Bus.Packet (List (Command Value)) (Boundary × Declarations Value)

def protocol (policy : Policy Boundary Value) (check : Check Value) :
    Protocol (Message Boundary Value) where
  domain messages := ∃ trace trailer, messages.Perm (Bus.canonical trace trailer)
  accepts messages := ∃ trace boundary declarations,
    messages.Perm (Bus.canonical trace (boundary, declarations)) ∧
    accepts policy check boundary declarations trace

theorem protocol_eq (policy : Policy Boundary Value) :
    protocol policy journal = protocol policy snapshots := by rw [journal_eq]

/-- Data-cell accesses only. Each write pays for its eventual inverse. -/
theorem journal_cost {commands : List (IR.Log.Cmd Nat Value)} {batch : IR.Log.Batch Nat Value}
    (issued : IR.Log.Lower commands batch) (undo : IR.Stack.check batch.undo)
    (markers : IR.Stack.check (batch.cuts ++ [.height 0])) :
    batch.cost ≤ (commands.map IR.Log.price).sum := by
  obtain ⟨entries, undoRun⟩ := (IR.Stack.correct _).mpr undo
  obtain ⟨_, markerRun⟩ := (IR.Stack.correct _).mpr markers
  obtain ⟨cuts, prefixRun, _⟩ := Run.splitAt batch.cuts [.height 0] markerRun
  have bound := IR.Log.cost (before := {}) (after := ⟨entries, cuts⟩) issued ⟨undoRun, prefixRun⟩
  exact Nat.le_trans (Nat.le_add_right ..) (by simpa using bound :
    batch.cost + 2 * entries.length ≤ (commands.map IR.Log.price).sum)

end ZkEvm.Lowering.Declared
