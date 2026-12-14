import ZkEvm.EVM.Steps

set_option autoImplicit false
namespace ZkEvm.EVM

def environment (opcode : Nat) : Body Next := do
  charge (match opcode with
    | 0x40 => 20
    | 0x47 => 5
    | 0x35 | 0x49 => 3
    | _ => 2)
  match opcode with
  | 0x30 => push (word (← context).owner.toNat)
  | 0x33 => push (word (← context).caller.toNat)
  | 0x34 => push (← context).value
  | 0x35 =>
    let offset ← pop
    push (← issue (.read .calldata offset.toNat))
  | 0x36 => push (word (← issue (.size .calldata)))
  | 0x38 => push (word (← issue (.size .activeCode)))
  | 0x3d => push (word (← issue (.size .returnData)))
  | 0x47 =>
    let account : Metadata ← issue (.inspect (← context).owner)
    push account.balance
  | _ =>
    let index ← if opcode == 0x40 || opcode == 0x49 then pop else pure 0
    push (← issue (.environment opcode index))
  fetch

def external (opcode : Nat) : Body Next := do
  let account ← touch (address (← pop))
  match opcode with
  | 0x31 => push account.balance
  | 0x3b => push (word account.length)
  | _ => push (if account.dead then 0 else account.digest)
  fetch

def copy (opcode : Nat) : Body Next := do
  let externalCode ← if opcode == 0x3c then do
      pure (← touch (address (← pop))).code
    else do
      charge 3
      pure 0
  let destination := (← pop).toNat
  let source := (← pop).toNat
  let size := (← pop).toNat
  charge (3 * wordsFor size)
  expand destination size
  match opcode with
  | 0x37 => perform (.copy .calldata source destination size)
  | 0x39 => perform (.copy .activeCode source destination size)
  | 0x3c => perform (.copy (.code externalCode) source destination size)
  | 0x3e =>
    let available : Nat ← issue (.size .returnData)
    if source + size > available then throw ()
    perform (.copy .returnData source destination size)
  | _ =>
    expand source size
    perform (.copy (.memory ⟨source, size⟩) 0 destination size)
  fetch

def memory (opcode : Nat) : Body Next := do
  charge 3
  let offset := (← pop).toNat
  if opcode == 0x51 then
    expand offset 32
    push (← issue (.read (.memory ⟨offset, 32⟩) 0))
  else
    let value ← pop
    expand offset (if opcode == 0x52 then 32 else 1)
    perform (.write offset value (opcode == 0x53))
  fetch

def hash : Body Next := do
  let offset := (← pop).toNat
  let size := (← pop).toNat
  charge (30 + 6 * wordsFor size)
  expand offset size
  push (← issue (.hash ⟨offset, size⟩))
  fetch

def emitLog (count : Nat) : Body Next := do
  writable
  let offset := (← pop).toNat
  let size := (← pop).toNat
  charge (375 * (count + 1) + 8 * size)
  let topics ← (List.range count).mapM fun _ => pop
  expand offset size
  perform (.log topics ⟨offset, size⟩)
  fetch

/-- Warm charge and signed refund change. The first cold access adds 2100. -/
def storagePrice (original current next : Word) : Nat × Int :=
  if current == next then (100, 0)
  else if original == current then
    if original == 0 then (20000, 0) else (2900, if next == 0 then 4800 else 0)
  else
    let undo : Int := if original != 0 && current == 0 then -4800 else 0
    let clear : Int := if original != 0 && next == 0 then 4800 else 0
    let reset : Int := if original != next then 0 else if original == 0 then 19900 else 2800
    (100, undo + clear + reset)

def storage (opcode : Nat) : Body Next := do
  let key ← pop
  match opcode with
  | 0x54 =>
    let (value, warm) ← issue (.sload key)
    charge (if warm then 100 else 2100)
    push value
  | 0x55 =>
    writable
    if (← get).gas ≤ 2300 then throw ()
    let next ← pop
    let slot : Slot ← issue (.slot key)
    let (cost, refund) := storagePrice slot.original slot.value next
    charge (cost + if slot.warm then 0 else 2100)
    if slot.value != next then perform (.save key next refund)
  | 0x5c =>
    charge 100
    push (← issue (.tload key))
  | _ =>
    writable
    charge 100
    perform (.tstore key (← pop))
  fetch

end ZkEvm.EVM
