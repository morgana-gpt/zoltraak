import ZkEvm.IR.Family
import ZkEvm.Pipeline

/-! IR4. The application supplies control transitions on HotState. No permission or
opcode is built in. Cold fields are explicitly requested only when used.
Entering suspends a HotState value and a continuation. Both are checked on return.
Store IDs may be part of Key. All transactional keys share a checkpoint domain. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context

inductive Request (ColdValue Key Value : Type) where
  | cold (operation : KV.Op Nat ColdValue)
  | ram (name : Nat) (operation : KV.Op Nat Value)
  | stack (name : Nat) (operation : Stack.Op Value)
  | ordinary (operation : KV.Op Key Value)
  | transactional (operation : KV.Op Key Value)

abbrev Saved (HotState Continuation : Type) := HotState × Continuation
abbrev Cmd (HotState Continuation ColdValue Key Value : Type) :=
  Command (Saved HotState Continuation) (Request ColdValue Key Value)
abbrev Wire (HotState Continuation ColdValue Key Value : Type) :=
  Event (Saved HotState Continuation) (Request ColdValue Key Value)

structure Boundary (ColdValue Key Value : Type) where
  limit : Nat
  coldDefault : ColdValue
  zero : Value
  initial : KV.Map Key Value
  final : KV.Map Key Value
  txInitial : KV.Map Key Value
  txFinal : KV.Map Key Value
  outcome : Exit

variable {HotState Continuation ColdValue Key Value : Type}

abbrev LocalId := Nat × Nat

def coldOp : Wire HotState Continuation ColdValue Key Value → Option (Nat × KV.Op Nat ColdValue)
  | .act frameId (.cold operation) => some (frameId, operation)
  | _ => none

def ramOp : Wire HotState Continuation ColdValue Key Value → Option (LocalId × KV.Op Nat Value)
  | .act frameId (.ram name operation) => some ((frameId, name), operation)
  | _ => none

def stackOp : Wire HotState Continuation ColdValue Key Value → Option (LocalId × Stack.Op Value)
  | .act frameId (.stack name operation) => some ((frameId, name), operation)
  | _ => none

def ordinaryOp : Wire HotState Continuation ColdValue Key Value → Option (KV.Op Key Value)
  | .act _ (.ordinary operation) => some operation
  | _ => none

def txOp : Wire HotState Continuation ColdValue Key Value → Option (Log.Cmd Key Value)
  | .act _ (.transactional operation) => some (.act operation)
  | .act .. => none
  | .enter .. => some .save
  | .leave _ _ _ outcome => some outcome.close

def transaction (outcome : Exit)
    (annotatedEvents : List (Wire HotState Continuation ColdValue Key Value)) : List (Log.Cmd Key Value) :=
  [.save] ++ annotatedEvents.filterMap txOp ++ [outcome.close]

structure IR4 (HotState Continuation ColdValue Key Value : Type) where
  boundary : Boundary ColdValue Key Value
  commands : List (Cmd HotState Continuation ColdValue Key Value)

/-- IR3 uses explicit frame names. They are private advice checked by the
cursor and continuation Stacklet, never supplied by a local command. -/
def lower43 [DecidableEq Key] (trace : IR4 HotState Continuation ColdValue Key Value)
    (annotatedEvents : List (Wire HotState Continuation ColdValue Key Value)) : Bundle :=
  let boundary := trace.boundary
  let control : Bundle := ⟨_, .choose (fun _ : Unit => annotatedEvents.map erase = trace.commands)
    fun _ => controlCode boundary.limit annotatedEvents⟩
  let cold := family (Code.ram boundary.coldDefault) (annotatedEvents.filterMap coldOp)
  let ram := family (Code.ram boundary.zero) (annotatedEvents.filterMap ramOp)
  let stacks := family (Code.stack (by decide)) (annotatedEvents.filterMap stackOp)
  let ordinary : Bundle := ⟨_, .kv boundary.initial (annotatedEvents.filterMap ordinaryOp) boundary.final⟩
  let transactional : Bundle := ⟨_, .txn (by decide) boundary.txInitial (transaction boundary.outcome annotatedEvents) boundary.txFinal⟩
  control.pair (cold.pair (ram.pair (stacks.pair (ordinary.pair transactional))))

variable [DecidableEq HotState] [DecidableEq Continuation] [DecidableEq Key]

/-- Upper semantics. Every frame starts with fresh resources, the ordinary
map survives rollback and the transactional map uses logical snapshots. -/
def legalTrace (trace : IR4 HotState Continuation ColdValue Key Value)
    (annotatedEvents : List (Wire HotState Continuation ColdValue Key Value)) : Prop :=
  let boundary := trace.boundary
  annotatedEvents.map erase = trace.commands ∧ validControl boundary.limit annotatedEvents ∧
  (∀ frameId, ∃ finalState, Run KV.step (fun _ => boundary.coldDefault) (project frameId (annotatedEvents.filterMap coldOp)) finalState) ∧
  (∀ localId, ∃ finalState, Run KV.step (fun _ => boundary.zero) (project localId (annotatedEvents.filterMap ramOp)) finalState) ∧
  (∀ localId, ∃ finalState, Run Stack.step [] (project localId (annotatedEvents.filterMap stackOp)) finalState) ∧
  Run KV.step boundary.initial (annotatedEvents.filterMap ordinaryOp) boundary.final ∧
  Scope.accepts KV.step boundary.txInitial (transaction boundary.outcome annotatedEvents) boundary.txFinal

def IR4.accepts (trace : IR4 HotState Continuation ColdValue Key Value) : Prop :=
  ∃ annotatedEvents, legalTrace trace annotatedEvents

private theorem pair_iff (left right : Bundle) : (left.pair right).ok ↔ left.ok ∧ right.ok := Iff.rfl

/-- Sound for every proposed assignment of IDs, complete for the same IDs. -/
theorem lower43_iff (trace : IR4 HotState Continuation ColdValue Key Value)
    (annotatedEvents : List (Wire HotState Continuation ColdValue Key Value)) :
    legalTrace trace annotatedEvents ↔ (lower43 trace annotatedEvents).ok := by
  simp only [lower43, pair_iff, legalTrace, control_iff]
  rw [family_iff _ (by exact ⟨_, .nil _⟩), family_iff _ (by exact ⟨_, .nil _⟩),
    family_iff _ (by exact ⟨_, .nil _⟩)]
  change _ ↔ (∃ _ : Unit, annotatedEvents.map erase = trace.commands ∧ holds (controlCode trace.boundary.limit annotatedEvents)) ∧ _
  simp only [exists_const, and_assoc]
  rfl

/-- Resource side of the IR0 interface. Every history, including internal
continuation, undo and checkpoint histories, shares one tagged balance. -/
def lowered [DecidableEq Key] (trace : IR4 HotState Continuation ColdValue Key Value) : Prop :=
  ∃ annotatedEvents, Tagged.accepts (compile (lower43 trace annotatedEvents).body)

theorem hierarchy (trace : IR4 HotState Continuation ColdValue Key Value) : trace.accepts ↔ lowered trace :=
  exists_congr fun annotatedEvents => (lower43_iff trace annotatedEvents).trans (compile_iff _)

end ZkEvm.IR
