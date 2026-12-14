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
    push (decode (slice (← context).calldata offset.toNat 32))
  | 0x36 => push (word (← context).calldata.length)
  | 0x38 => push (word (← context).code.entries.size)
  | 0x3d => push (word (← issue .returnData).bytes.length)
  | 0x47 => push (← issue (.inspect (← context).owner)).value
  | _ =>
    let index ← if opcode == 0x40 || opcode == 0x49 then pop else pure 0
    push (← issue (.environment opcode index)).value
  fetch

def external (crypto : Primitives) (opcode : Nat) : Body Next := do
  let account ← touch (address (← pop))
  match opcode with
  | 0x31 => push account.value
  | 0x3b => push (word account.code.entries.size)
  | _ => push (if account.dead then 0 else crypto.keccak account.code.bytes)
  fetch

def copy (opcode : Nat) : Body Next := do
  let externalCode ← if opcode == 0x3c then do
      pure (← touch (address (← pop))).code
    else do
      charge 3
      pure (default : LoadedCode)
  let destination := (← pop).toNat
  let source := (← pop).toNat
  let size := (← pop).toNat
  charge (3 * wordsFor size)
  expand destination size
  let data ← match opcode with
    | 0x37 => do pure (slice (← context).calldata source size)
    | 0x39 => do pure (← issue (.codeSlice source size)).bytes
    | 0x3c => pure (externalCode.slice source size)
    | 0x3e => do
      let bytes := (← issue .returnData).bytes
      if source + size > bytes.length then throw ()
      pure (slice bytes source size)
    | _ => load source size
  perform (.write destination data)
  fetch

def memory (opcode : Nat) : Body Next := do
  charge 3
  let offset := (← pop).toNat
  if opcode == 0x51 then push (decode (← load offset 32))
  else
    let size := if opcode == 0x52 then 32 else 1
    let value ← pop
    expand offset size
    perform (.write offset (encode size value.toNat))
  fetch

def hash (crypto : Primitives) : Body Next := do
  let offset := (← pop).toNat
  let size := (← pop).toNat
  charge (30 + 6 * wordsFor size)
  push (crypto.keccak (← load offset size))
  fetch

def emitLog (count : Nat) : Body Next := do
  writable
  let offset := (← pop).toNat
  let size := (← pop).toNat
  charge (375 * (count + 1) + 8 * size)
  let topics ← (List.range count).mapM fun _ => pop
  perform (.log topics (← load offset size))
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
    let slot ← issue (.slot key)
    charge (if slot.warm then 100 else 2100)
    push slot.value
  | 0x55 =>
    writable
    if (← get).gas ≤ 2300 then throw ()
    let next ← pop
    let slot ← issue (.slot key)
    let (cost, refund) := storagePrice slot.original slot.value next
    charge (cost + if slot.warm then 0 else 2100)
    perform (.save key next refund)
  | 0x5c =>
    charge 100
    push (← issue (.tload key)).value
  | _ =>
    writable
    charge 100
    perform (.tstore key (← pop))
  fetch

end ZkEvm.EVM
