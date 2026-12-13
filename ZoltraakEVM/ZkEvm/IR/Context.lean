import ZkEvm.IR.Family
import ZkEvm.Pipeline

/-! IR4. The application supplies control transitions on Hot. No permission or
opcode is built in. Cold fields are explicitly requested only when used.
Entering suspends a Hot value and a continuation. Both are checked on return.
Store IDs may be part of K. All transactional keys share a checkpoint domain. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Context

inductive Request (Cold K V : Type) where
  | cold (op : KV.Op Nat Cold)
  | ram (name : Nat) (op : KV.Op Nat V)
  | stack (name : Nat) (op : Stack.Op V)
  | ordinary (op : KV.Op K V)
  | transactional (op : KV.Op K V)

abbrev Saved (Hot Cont : Type) := Hot × Cont
abbrev Cmd (Hot Cont Cold K V : Type) :=
  Command (Saved Hot Cont) (Request Cold K V)
abbrev Wire (Hot Cont Cold K V : Type) :=
  Event (Saved Hot Cont) (Request Cold K V)

structure Boundary (Cold K V : Type) where
  limit : Nat
  coldDefault : Cold
  zero : V
  initial : KV.Map K V
  final : KV.Map K V
  txInitial : KV.Map K V
  txFinal : KV.Map K V
  outcome : Exit

variable {H D C K V : Type}

abbrev LocalId := Nat × Nat

def coldOp : Wire H D C K V → Option (Nat × KV.Op Nat C)
  | .act f (.cold op) => some (f,op)
  | _ => none

def ramOp : Wire H D C K V → Option (LocalId × KV.Op Nat V)
  | .act f (.ram name op) => some ((f,name),op)
  | _ => none

def stackOp : Wire H D C K V → Option (LocalId × Stack.Op V)
  | .act f (.stack name op) => some ((f,name),op)
  | _ => none

def ordinaryOp : Wire H D C K V → Option (KV.Op K V)
  | .act _ (.ordinary op) => some op
  | _ => none

def txOp : Wire H D C K V → Option (Log.Cmd K V)
  | .act _ (.transactional op) => some (.act op)
  | .act .. => none
  | .enter .. => some .save
  | .leave _ _ _ why => some why.close

def transaction (why : Exit) (es : List (Wire H D C K V)) : List (Log.Cmd K V) :=
  [.save] ++ es.filterMap txOp ++ [why.close]

structure IR4 (H D C K V : Type) where
  boundary : Boundary C K V
  commands : List (Cmd H D C K V)

/-- IR3 uses explicit frame names. They are private advice checked by the
cursor and continuation Stacklet, never supplied by a local command. -/
def lower43 [DecidableEq K] (p : IR4 H D C K V) (es : List (Wire H D C K V)) : Bundle :=
  let b := p.boundary
  let control : Bundle := ⟨_, .choose (fun _ : Unit => es.map erase = p.commands)
    fun _ => controlCode b.limit es⟩
  let cold := family (Code.ram b.coldDefault) (es.filterMap coldOp)
  let ram := family (Code.ram b.zero) (es.filterMap ramOp)
  let stacks := family (Code.stack (by decide)) (es.filterMap stackOp)
  let ordinary : Bundle := ⟨_,.kv b.initial (es.filterMap ordinaryOp) b.final⟩
  let tx : Bundle := ⟨_,.txn (by decide) b.txInitial (transaction b.outcome es) b.txFinal⟩
  control.pair (cold.pair (ram.pair (stacks.pair (ordinary.pair tx))))

variable [DecidableEq H] [DecidableEq D] [DecidableEq K]

/-- Upper semantics. Every frame starts with fresh resources, the ordinary
map survives rollback and the transactional map uses logical snapshots. -/
def legalTrace (p : IR4 H D C K V) (es : List (Wire H D C K V)) : Prop :=
  let b := p.boundary
  es.map erase = p.commands ∧ validControl b.limit es ∧
  (∀ f, ∃ t, Run KV.step (fun _ => b.coldDefault) (project f (es.filterMap coldOp)) t) ∧
  (∀ i, ∃ t, Run KV.step (fun _ => b.zero) (project i (es.filterMap ramOp)) t) ∧
  (∀ i, ∃ t, Run Stack.step [] (project i (es.filterMap stackOp)) t) ∧
  Run KV.step b.initial (es.filterMap ordinaryOp) b.final ∧
  Scope.accepts KV.step b.txInitial (transaction b.outcome es) b.txFinal

def IR4.accepts (p : IR4 H D C K V) : Prop := ∃ es, legalTrace p es

private theorem pair_iff (a b : Bundle) : (a.pair b).ok ↔ a.ok ∧ b.ok := Iff.rfl

/-- Sound for every proposed assignment of IDs, complete for the same IDs. -/
theorem lower43_iff (p : IR4 H D C K V) (es : List (Wire H D C K V)) :
    legalTrace p es ↔ (lower43 p es).ok := by
  simp only [lower43, pair_iff, legalTrace, control_iff]
  rw [family_iff _ (by exact ⟨_,.nil _⟩), family_iff _ (by exact ⟨_,.nil _⟩),
    family_iff _ (by exact ⟨_,.nil _⟩)]
  change _ ↔ (∃ _ : Unit, es.map erase = p.commands ∧ holds (controlCode p.boundary.limit es)) ∧ _
  simp only [exists_const, and_assoc]
  rfl

/-- Resource side of the IR0 interface. Every history, including internal
continuation, undo and checkpoint histories, shares one tagged balance. -/
def lowered [DecidableEq K] (p : IR4 H D C K V) : Prop :=
  ∃ es, Tagged.accepts (compile (lower43 p es).body)

theorem hierarchy (p : IR4 H D C K V) : p.accepts ↔ lowered p :=
  exists_congr fun es => (lower43_iff p es).trans (compile_iff _)

end ZkEvm.IR
