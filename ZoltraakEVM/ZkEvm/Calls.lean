import ZkEvm.Pipeline

/-! EVM-facing vocabulary. This file specifies the split at message entry and
    return. The fork-specific opcode relation justifies the arguments at each
    boundary, including gas, value transfer and deployment finalization. -/
set_option autoImplicit false
namespace ZkEvm.Evm
open Context

abbrev Word := BitVec 256
abbrev Address := BitVec 160
abbrev Bytes := List UInt8

inductive Area where
  | persistent | transient
  deriving Repr, DecidableEq

structure Key where
  area : Area
  owner : Address
  slot : Word
  deriving Repr, DecidableEq

structure Env where
  owner : Address
  code : Address                 -- resolved code source
  sender : Address
  value : Word
  isStatic : Bool
  deriving Repr, DecidableEq

inductive Kind where
  | call | staticCall | callCode | delegateCall
  deriving Repr, DecidableEq

/-- Use after the caller-side checks. Target and resolved code may differ.
    Frame allocation is a separate operation, including on delegate calls. -/
def child (parent : Env) (kind : Kind) (target code : Address) (amount : Word) : Env :=
  match kind with
  | .call => ⟨target, code, parent.owner, amount, parent.isStatic⟩
  | .staticCall => ⟨target, code, parent.owner, 0, true⟩
  | .callCode => ⟨parent.owner, code, parent.owner, amount, parent.isStatic⟩
  | .delegateCall => { parent with code := code }

inductive Result where
  | success (gas : Nat) (data : Bytes)
  | reverted (gas : Nat) (data : Bytes)
  | fault
  deriving Repr, DecidableEq

def Result.status : Result → Exit
  | .success .. => .success
  | .reverted .. => .reverted
  | .fault => .fault

structure Saved (Local : Type) where
  env : Env
  caller : Local                 -- after call setup and gas reservation
  outOffset : Nat
  outSize : Nat
  deriving Repr, DecidableEq

structure Reply where
  ok : Bool
  gasBack : Nat
  returnData : Bytes
  copyAt : Nat
  copy : Bytes
  deriving Repr, DecidableEq

/-- CALL-family return only. The copy is a prefix overwrite, with the rest
    of caller memory untouched. The separate returndata buffer is untruncated. -/
def reply {Local : Type} (k : Saved Local) (r : Result) : Reply :=
  match r with
  | .success gas bs => ⟨true, gas, bs, k.outOffset, bs.take k.outSize⟩
  | .reverted gas bs => ⟨false, gas, bs, k.outOffset, bs.take k.outSize⟩
  | .fault => ⟨false, 0, [], k.outOffset, []⟩

inductive Access where
  | load (area : Area) (slot reply : Word)
  | store (area : Area) (slot value : Word)
  deriving Repr, DecidableEq

/-- Frame-specific checks for storage only. SSTORE gas, the original slot value
    and account existence are obligations of the fork's local transition. -/
def storage (env : Env) : Access → Option (KV.Op Key Word)
  | .load a k v => some (.read ⟨a, env.owner, k⟩ v)
  | .store a k v =>
    if env.isStatic then none else some (.write ⟨a, env.owner, k⟩ v)

variable {Local E : Type}

/-- A prepared continuation is paired with its matching resume. The enter
    event precedes callee-side changes, the leave event precedes resumption. -/
def enter (p c : Nat) (k : Saved Local) : Event (Saved Local) E := .enter p c k

def resume (c p : Nat) (k : Saved Local) (r : Result) : Event (Saved Local) E × Reply :=
  (.leave c p k r.status, reply k r)

/-- B is an additional reversible substate, e.g. warm sets, accounts, logs
    and a signed refund counter. All parts share one checkpoint stack. -/
def worldStep {B : Type} (other : Step B E) :
    Step (KV.Map Key Word × B) (Sum (KV.Op Key Word) E)
  | (m,b), .inl op, (m',b') => KV.step m op m' ∧ b' = b
  | (m,b), .inr op, (m',b') => m' = m ∧ other b op b'

/-- Project every checkpoint to every reversible store, even if the store
    has no ordinary operations in that scope. -/
def projectCmd {A D : Type} (f : A → Option D) : Scope.Cmd A → List (Scope.Cmd D)
  | .act a => ((f a).map Scope.Cmd.act).toList
  | .save => [.save]
  | .release => [.release]
  | .restore => [.restore]

/-- Distribution law, proved in WorldProof. This is what permits a standalone storage
    journal alongside an unrelated rollback implementation for other state. -/
def WorldSplit {B : Type} (other : Step B E) : Prop :=
  ∀ m b ops m' b', Scope.accepts (worldStep other) (m,b) ops (m',b') ↔
    Scope.accepts KV.step m (ops.flatMap (projectCmd Sum.getLeft?)) m' ∧
    Scope.accepts other b (ops.flatMap (projectCmd Sum.getRight?)) b'

end ZkEvm.Evm
