import ZkEvm.EVM.Steps

set_option autoImplicit false
namespace ZkEvm.EVM

def nativeAddress (target : Address) : Bool :=
  (1 ≤ target.toNat && target.toNat ≤ 17) || target.toNat == 256

def forward (requested : Nat) : Body Nat := do
  let available := (← get).gas
  let gas := min requested (available - available / 64)
  charge gas
  return gas

def cannotEnter (amount : Word) : Body Bool := do
  let depth : Fin 1025 ← issue .depth
  if depth.val ≥ 1024 then return true
  if amount == 0 then return false
  let account : Metadata ← issue (.inspect (← context).owner)
  return account.balance < amount

def invoke (call : Call) (code : CodeId) (native : Bool) : Body Next := do
  let gas := (← forward call.gas) + if call.amount == 0 then 0 else 2300
  if ← cannotEnter call.amount then
    modify fun current => {current with gas := current.gas + gas}
    push 0
    return ← fetch
  let parent ← context
  let delegate := call.opcode == 0xf4
  let child : Context := {
    owner := if delegate || call.opcode == 0xf2 then parent.owner else call.target
    caller := if delegate then parent.caller else parent.owner
    value := if delegate then parent.value else call.amount
    static := parent.static || call.opcode == 0xfa
    code }
  perform (.enter child call.input (← get) (.call call.outputOffset call.outputSize))
  if call.opcode == 0xf1 && call.amount != 0 then perform (.transfer call.target call.amount)
  set ({gas := gas} : Registers)
  if native then return .inl (.native call.target)
  fetch

def resolve (call : Call) : Body Next := do
  let account ← touch call.target
  if call.amount != 0 then
    charge 9000
    if call.opcode == 0xf1 && account.dead then charge 25000
  if let some target := account.delegate then
    let destination ← touch target
    return ← invoke call destination.code false
  invoke call account.code (nativeAddress call.target)

def prepareCall (opcode : Nat) : Body Next := do
  let gas := (← pop).toNat
  let target := address (← pop)
  let amount ← if opcode == 0xf1 || opcode == 0xf2 then pop else pure 0
  if opcode == 0xf1 && amount != 0 then writable
  let inputOffset := (← pop).toNat
  let inputSize := (← pop).toNat
  let outputOffset := (← pop).toNat
  let outputSize := (← pop).toNat
  expand outputOffset outputSize
  expand inputOffset inputSize
  let input : Range := ⟨inputOffset, inputSize⟩
  perform .clearReturnData
  resolve {opcode, target, gas, amount, input, outputOffset, outputSize}

def createAddress (crypto : Primitives) (owner : Address) (nonce : Nat) (salted : Option (Word × Word)) : Address :=
  let sender := encode 20 owner.toNat
  let preimage := match salted with
    | some (salt, digest) => [0xff] ++ sender ++ encode 32 salt.toNat ++ encode 32 digest.toNat
    | none =>
      let width := nonce.log2 / 8 + 1
      let counter := if nonce == 0 then [0x80] else if nonce < 128 then [UInt8.ofNat nonce]
        else UInt8.ofNat (128 + width) :: encode width nonce
      UInt8.ofNat (192 + 21 + counter.length) :: 0x94 :: sender ++ counter
  address (crypto.keccak preimage)

def launch (creation : Creation) (target : Address) : Body Next := do
  let gas ← forward (← get).gas
  if (← issue (.touch target)).occupied then
    push 0
    return ← fetch
  let child : Context := {owner := target, caller := (← context).owner
                          value := creation.amount}
  perform (.enter child creation.initcode (← get) (.create target))
  perform (.initAccount target)
  perform (.transfer target creation.amount)
  set ({gas := gas} : Registers)
  fetch

def create (crypto : Primitives) (creation : Creation) : Body Next := do
  let owner := (← context).owner
  let creator : Metadata ← issue (.inspect owner)
  let depth : Fin 1025 ← issue .depth
  if creator.nonce ≥ 2^64 - 1 || depth.val ≥ 1024 || creator.balance < creation.amount then
    push 0
    return ← fetch
  let salted ← match creation.salt with
    | none => pure none
    | some salt => do pure (some (salt, ← issue (.hash creation.initcode)))
  let target := createAddress crypto owner creator.nonce salted
  perform .increment
  launch creation target

def prepareCreate (crypto : Primitives) (salted : Bool) : Body Next := do
  writable
  let amount ← pop
  let offset := (← pop).toNat
  let size := (← pop).toNat
  let salt ← if salted then do pure (some (← pop)) else pure none
  if size > 49152 then throw ()
  charge (32000 + (if salted then 8 else 2) * wordsFor size)
  expand offset size
  let initcode : Range := ⟨offset, size⟩
  perform .clearReturnData
  create crypto {amount, initcode, salt}

def resume (parent : Caller) (result : Result) (output : Source) : Body Next := do
  let success := result.status == .success
  perform (.leave success output)
  let .suspended continuation := parent | return .inr result
  set {continuation.registers with gas := continuation.registers.gas + result.gas}
  match continuation.resume with
  | .call offset size =>
    let copied := min size result.size
    if result.size != 0 && size != 0 then perform (.copy .returnData 0 offset copied)
    push (flag success)
  | .create target => push (if success then word target.toNat else 0)
  fetch

def finish (status : Status) (output : Source := .empty) (size : Nat := 0) : Body Next := do
  let parent : Caller ← issue .parent
  let remaining := (← get).gas
  let gas := if status == .fault then 0 else remaining
  if status == .success then
    let creation := match parent with
      | .suspended ⟨_, .create _⟩ => true
      | .root creating => creating
      | _ => false
    if creation then
      let cost := 200 * size
      if size > 24576 || gas < cost then return ← resume parent ⟨.fault, 0, 0⟩ .empty
      if size != 0 then
        let first : Word ← issue (.read output 0)
        if first >>> 248 == 0xef then return ← resume parent ⟨.fault, 0, 0⟩ .empty
      perform (.deploy (← issue (.loadCode output)))
      if let .root _ := parent then return ← resume parent ⟨.success, gas - cost, size⟩ output
      return ← resume parent ⟨.success, gas - cost, 0⟩ .empty
  resume parent ⟨status, gas, size⟩ output

def runNative (target : Address) : Body Next := do
  let some (cost, size) ← issue (.native target (← get).gas) | throw ()
  charge cost
  finish .success .returnData size

def destroy : Body Next := do
  writable
  let beneficiary := address (← pop)
  let recipient : Metadata ← issue (.touch beneficiary)
  let account : Metadata ← issue (.inspect (← context).owner)
  charge (5000 + (if recipient.warm then 0 else 2600) +
    (if account.balance != 0 && recipient.dead then 25000 else 0))
  perform (.destroy beneficiary)
  finish .success

end ZkEvm.EVM
