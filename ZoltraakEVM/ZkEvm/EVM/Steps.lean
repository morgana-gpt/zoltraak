import ZkEvm.EVM.Resources

set_option autoImplicit false
namespace ZkEvm.EVM

abbrev ScriptBody := Script.Code Reply
abbrev Body := StateT Registers (ExceptT Unit ScriptBody)

def issue (command : Command) : Body (Reply command) :=
  liftM (Script.request (Answer := Reply) command)

def perform (command : Command) (_unit : Reply command = Unit := by rfl) : Body Unit := do
  discard <| issue command

def pop : Body Word := do
  let some value ← issue .pop | throw ()
  return value

def push (value : Word) : Body Unit := do
  let ok : Bool ← issue (.push value)
  unless ok do throw ()

def context : Body Context := issue .context
def writable : Body Unit := do if (← context).static then throw ()

def charge (cost : Nat) : Body Unit := do
  let current ← get
  if current.gas < cost then throw ()
  set {current with gas := current.gas - cost}

def memoryCost (words : Nat) : Nat := 3 * words + words * words / 512

def expand (offset size : Nat) : Body Unit := do
  if size == 0 then return
  let current ← get
  let words := wordsFor (offset + size)
  if current.words < words then
    charge (memoryCost words - memoryCost current.words)
    modify fun registers => {registers with words}

def touch (target : Address) : Body Metadata := do
  let account : Metadata ← issue (.touch target)
  charge (if account.warm then 100 else 2600)
  return account

structure Call where
  opcode : Nat
  target : Address
  gas : Nat
  amount : Word
  input : Range
  outputOffset : Nat
  outputSize : Nat

structure Creation where
  amount : Word
  initcode : Range
  salt : Option Word

inductive Dispatch where
  | entry
  | opcode (byte : UInt8)
  | native (target : Address)

abbrev Next := Dispatch ⊕ Result

def fetch : Body Next := do
  let pc := (← get).pc
  let opcode ← issue (.fetch pc)
  modify fun registers => {registers with pc := pc + 1}
  return .inl (.opcode opcode)

def flag (value : Bool) : Word := if value then 1 else 0

def signedExtend (index value : Word) : Word :=
  let shift := 8 * (31 - index.toNat)
  (value <<< shift).sshiftRight shift

def binary (opcode : Nat) (left right : Word) : Word :=
  match opcode with
  | 0x01 => left + right
  | 0x02 => left * right
  | 0x03 => left - right
  | 0x04 => left / right
  | 0x05 => left.sdiv right
  | 0x06 => if right == 0 then 0 else left % right
  | 0x07 => if right == 0 then 0 else left.srem right
  | 0x0b => signedExtend left right
  | 0x10 => flag (left < right)
  | 0x11 => flag (left > right)
  | 0x12 => flag (left.slt right)
  | 0x13 => flag (right.slt left)
  | 0x14 => flag (left == right)
  | 0x16 => left &&& right
  | 0x17 => left ||| right
  | 0x18 => left ^^^ right
  | 0x1a => if left.toNat ≥ 32 then 0 else (right >>> (8 * (31 - left.toNat))) &&& 255
  | 0x1b => right <<< min 256 left.toNat
  | 0x1c => right >>> min 256 left.toNat
  | 0x1d => right.sshiftRight (min 256 left.toNat)
  | _ => 0

/-- Repeated squaring, bounded by the width of the exponent. -/
def power (base exponent : Word) : Word :=
  let rec loop : Nat → Word → Word → Word → Word
    | 0, _, _, accumulator => accumulator
    | remaining + 1, factor, bits, accumulator =>
      if bits == 0 then accumulator else
      loop remaining (factor * factor) (bits >>> 1)
        (if bits.getLsbD 0 then accumulator * factor else accumulator)
  loop 256 base exponent 1

def arithmetic (opcode : Nat) : Body Next := do
  let left ← pop
  if opcode == 0x15 || opcode == 0x19 || opcode == 0x1e then
    charge (if opcode == 0x1e then 5 else 3)
    push (if opcode == 0x15 then flag (left == 0) else if opcode == 0x19 then ~~~left else left.clz)
    return ← fetch
  let right ← pop
  if opcode == 0x0a then
    let length := if right == 0 then 0 else right.toNat.log2 / 8 + 1
    charge (10 + 50 * length)
    push (power left right)
    return ← fetch
  if opcode == 8 || opcode == 9 then
    charge 8
    let modulus ← pop
    let wide := if opcode == 8 then left.toNat + right.toNat else left.toNat * right.toNat
    push (if modulus == 0 then 0 else word (wide % modulus.toNat))
    return ← fetch
  charge (if [2,4,5,6,7,11].contains opcode then 5 else 3)
  push (binary opcode left right)
  fetch

private def jumpTo (destination : Nat) (opcode : UInt8) : Body Next := do
  if opcode != 0x5b then throw ()
  modify fun registers => {registers with pc := destination + 1}
  return .inl (.opcode 0x5b)

def jump (destination : Nat) : Body Next := do
  jumpTo destination (← issue (.fetch destination))

def stackControl (opcode : Nat) : Body Next := do
  if opcode == 0x56 || opcode == 0x57 then
    charge (if opcode == 0x56 then 8 else 10)
    let destination ← pop
    if opcode == 0x57 then
      if (← pop) == 0 then return ← fetch
    return ← jump destination.toNat
  if opcode ≥ 0x80 then
    charge 3
    if opcode < 0x90 then
      let ok : Bool ← issue (.dup (opcode - 0x80))
      unless ok do throw ()
    else
      let ok : Bool ← issue (.swap (opcode - 0x8f))
      unless ok do throw ()
  else if opcode ≥ 0x60 then
    charge 3
    let pc := (← get).pc
    let size := pushWidth opcode
    push (← issue (.immediate pc ⟨size, by unfold size pushWidth; split <;> omega⟩))
    modify fun registers => {registers with pc := pc + size}
  else
    charge (if opcode == 0x5b then 1 else 2)
    match opcode with
    | 0x50 => discard pop
    | 0x58 => push (word ((← get).pc - 1))
    | 0x59 => push (word ((← get).words * 32))
    | 0x5a => push (word (← get).gas)
    | 0x5b => pure ()
    | _ => push 0
  fetch

/-- Destination validation makes exactly one request, including on failure. -/
theorem jump_lookup (crypto : Primitives) (destination : Nat) (registers : Registers) (store : Store) :
    Script.run (Lowering.Driver.handler (handle crypto)) store ((jump destination).run registers).run =
      some ((if store.frame.image.fetch destination == 0x5b then
          .ok (.inl (.opcode 0x5b), {registers with pc := destination + 1})
        else .error ()), store, [⟨.fetch destination, (handle crypto (.fetch destination) store).1⟩]) := by
  let response := (handle crypto (.fetch destination) store).1
  let runAfter := fun opcode => do
    let (result, after, tail) ← Script.run (Lowering.Driver.handler (handle crypto)) store
      ((jumpTo destination opcode).run registers).run
    return (result, after, (⟨Command.fetch destination, response⟩ : Sigma Reply) :: tail)
  change runAfter (store.frame.image.fetch destination) = _
  generalize store.frame.image.fetch destination = opcode
  by_cases correct : opcode = 0x5b
  · subst opcode; rfl
  · have failed : jumpTo destination opcode = throw () := by
      simp [jumpTo, correct]
      rfl
    unfold runAfter
    rw [failed, ite_eq_right (by simpa using correct)]
    rfl

end ZkEvm.EVM
