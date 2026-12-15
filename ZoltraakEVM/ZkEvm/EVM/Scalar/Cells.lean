import ZkEvm.EVM
import ZkEvm.EVM.Fixed.Keccak

/-! A cell contains one scalar or a fixed record of scalars. A handle into a
cryptographic accelerator is opaque. No command can inspect the handle. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

structure Devices where
  crypto : Primitives
  start : Nat → Nat
  absorb : Nat → Word → Nat
  native : Nat → Address → Nat → Option (Nat × Nat × Nat)
  output : Nat → Nat → Word

inductive Region where
  | ram (frame : Nat)
  | code (id : Nat)
  | input (id : Nat)
  | native (id : Nat)
  | log (id : Nat)
  deriving DecidableEq

structure Slice where
  region : Region := .input 0
  offset : Nat := 0
  size : Nat := 0
  deriving Inhabited

structure Image where
  id : Nat := 0
  size : Nat := 0
  deriving Inhabited

structure Active where
  id : Nat := 0
  height : Nat := 0
  image : Image := {}
  deriving Inhabited

structure Saved where
  active : Active
  continuation : Continuation
  mark : Nat

structure Header where
  nonce : Nat := 0
  balance : Word := 0
  code : Nat := 0
  generation : Nat := 0
  occupiedSlots : Nat := 0
  /-- Only nonemptiness is known until an exact count becomes observable. -/
  sparse : Bool := false
  /-- Computed when deploying fresh code. Old IDs already determine their digest. -/
  deployedHash : Word := 0
  deriving Inhabited

structure CodeInfo where
  size : Nat := 0
  digest : Word := 0
  delegate : Option Address := none
  deriving Inhabited

inductive Location where
  | account (owner : Address)
  | slot (owner : Address) (generation : Nat) (key : Word)
  | warm (owner : Address)
  | warmSlot (owner : Address) (key : Word)
  | transient (owner : Address) (key : Word)
  | created (owner : Address)
  | destroyed (owner : Address)
  | refund | logs
  deriving DecidableEq

inductive Datum where
  | header (data : Header)
  | word (value : Word)
  | count (value : Int)
  | empty
  deriving Inhabited

inductive Cell where
  | stack (frame index : Nat)
  | block (region : Region) (index : Nat)
  | starts (id index : Nat)
  | metadata (id : Nat)
  | context (frame : Nat)
  | calldata (frame : Nat)
  | output (frame : Nat)
  | parent (depth : Nat)
  | state (key : Location)
  | cardinality (owner : Address)
  | original (owner : Address) (slot : Word)
  | undo (index : Nat)
  | environment (opcode index : Nat)
  | logOwner (index : Nat)
  | logTopic (index position : Nat)
  | logSize (index : Nat)
  deriving DecidableEq

inductive Value where
  | zero
  | word (data : Word)
  | code (data : CodeInfo)
  | context (data : Context)
  | slice (data : Slice)
  | saved (data : Saved)
  | state (value : Datum)
  | undo (key : Location) (previous : Datum)
  | logSize (topics bytes : Nat)
  deriving Inhabited

abbrev Access := KV.Op Cell Value
abbrev Store := KV.Map Cell Value

structure Cursor where
  active : Active := {}
  depth : Nat := 0
  trail : Nat := 0
  fresh : Nat := 1
  creation : Bool := false

inductive Request where
  | read (cell : Cell)
  | write (cell : Cell) (value : Value)

def Response : Request → Type
  | .read _ => Value
  | .write .. => Unit

abbrev Code := Script.Code Response
abbrev M := StateT Cursor Code

def read (cell : Cell) : M Value := liftM (Script.request (Answer := Response) (.read cell))
def write (cell : Cell) (value : Value) : M Unit :=
  liftM (Script.request (Answer := Response) (.write cell value))

def reject {A : Type} : M A := fun _ => .reject

def fresh : M Nat := do
  let id := (← get).fresh
  modify fun cursor => {cursor with fresh := id + 1}
  return id

def readWord (cell : Cell) : M Word := do
  match ← read cell with
  | .word data => return data
  | .zero => return 0
  | _ => reject

def readSlice (cell : Cell) : M Slice := do
  match ← read cell with
  | .slice data => return data
  | .zero => return {}
  | _ => reject

def contextOf (id : Nat) : M Context := do
  let .context data ← read (.context id) | reject
  return data

def current : M Context := do contextOf (← get).active.id

def parent : M Saved := do
  let .saved data ← read (.parent (← get).depth) | reject
  return data

def info (id : Nat) : M CodeInfo := do
  let .code data ← read (.metadata id) | reject
  return data

def pop : M (Option Word) := do
  let frame := (← get).active
  if frame.height == 0 then return none
  modify fun cursor => {cursor with active.height := frame.height - 1}
  return some (← readWord (.stack frame.id (frame.height - 1)))

def push (value : Word) : M Bool := do
  let frame := (← get).active
  if frame.height ≥ 1024 then return false
  write (.stack frame.id frame.height) (.word value)
  modify fun cursor => {cursor with active.height := frame.height + 1}
  return true

def dup (index : Nat) : M Bool := do
  let frame := (← get).active
  if index ≥ frame.height || frame.height ≥ 1024 then return false
  push (← readWord (.stack frame.id (frame.height - 1 - index)))

def swap (index : Nat) : M Bool := do
  let frame := (← get).active
  if index ≥ frame.height then return false
  let top := Cell.stack frame.id (frame.height - 1)
  let other := Cell.stack frame.id (frame.height - 1 - index)
  let first ← readWord top
  let second ← readWord other
  write top (.word second)
  write other (.word first)
  return true

end ZkEvm.EVM.Scalar
