import ZkEvm.EVM.Steps

set_option autoImplicit false
namespace ZkEvm.EVM

def nativeAddress (target : Address) : Bool :=
  (1 ≤ target.toNat && target.toNat ≤ 17) || target.toNat == 256

def delegation (code : Bytes) : Option Address :=
  match code with
  | 0xef :: 1 :: 0 :: destination =>
    if destination.length == 20 then some (address (decode destination)) else none
  | _ => none

def forward (requested : Nat) : Body Nat := do
  let available := (← get).gas
  let gas := min requested (available - available / 64)
  charge gas
  return gas

def cannotEnter (amount : Word) : Body Bool := do
  let balance := (← issue (.inspect (← context).owner)).value
  let depth := (← issue .depth).value
  return balance < amount || depth.toNat ≥ 1024

def invoke (call : Call) (code : LoadedCode) (native : Bool) : Body Next := do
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
    code, calldata := call.input }
  perform (.enter child (← get) (.call call.outputOffset call.outputSize))
  if call.opcode == 0xf1 then perform (.transfer call.target call.amount)
  set ({gas := gas} : Registers)
  if native then return .inl (.native call.target)
  fetch

def resolve (call : Call) : Body Next := do
  let account ← touch call.target
  if call.amount != 0 then
    charge 9000
    if call.opcode == 0xf1 && account.dead then charge 25000
  if let some target := delegation account.code.bytes then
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
  let input ← load inputOffset inputSize
  perform (.setReturnData [])
  resolve {opcode, target, gas, amount, input, outputOffset, outputSize}

def createAddress (crypto : Primitives) (owner : Address) (nonce : Nat) (creation : Creation) : Address :=
  let sender := encode 20 owner.toNat
  let preimage := match creation.salt with
    | some salt => [0xff] ++ sender ++ encode 32 salt.toNat ++ encode 32 (crypto.keccak creation.initcode).toNat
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
                          value := creation.amount, code := .load creation.initcode}
  perform (.enter child (← get) (.create target))
  perform (.initAccount target)
  perform (.transfer target creation.amount)
  set ({gas := gas} : Registers)
  fetch

def create (crypto : Primitives) (creation : Creation) : Body Next := do
  let owner := (← context).owner
  let nonce := (← issue (.inspect owner)).nonce
  if nonce ≥ 2^64 - 1 || (← cannotEnter creation.amount) then
    push 0
    return ← fetch
  let target := createAddress crypto owner nonce creation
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
  let initcode ← load offset size
  perform (.setReturnData [])
  create crypto {amount, initcode, salt}

def resume (parent : Reply) (result : Result) : Body Next := do
  let success := result.status == .success
  perform (.leave success)
  let some continuation := parent.resume | return .inr result
  set {parent.registers with gas := parent.registers.gas + result.gas}
  perform (.setReturnData result.data)
  match continuation with
  | .call offset size =>
    perform (.write offset (result.data.take size))
    push (flag success)
  | .create target => push (if success then word target.toNat else 0)
  fetch

def finish (status : Status) (data : Bytes) : Body Next := do
  let parent ← issue .parent
  let remaining := (← get).gas
  let gas := if status == .fault then 0 else remaining
  if status == .success then
    let creation := match parent.resume with
      | some (.create _) => true
      | _ => parent.rootCreation
    if creation then
      let cost := 200 * data.length
      if data.length > 24576 || data.head? == some 0xef || gas < cost then
        return ← resume parent ⟨.fault, 0, []⟩
      perform (.deploy data)
      return ← resume parent ⟨.success, gas - cost, if parent.rootCreation then data else []⟩
  return ← resume parent ⟨status, gas, data⟩

def runNative (crypto : Primitives) (target : Address) : Body Next := do
  let some (cost, data) := crypto.precompile target (← context).calldata (← get).gas | throw ()
  charge cost
  finish .success data

def destroy : Body Next := do
  writable
  let beneficiary := address (← pop)
  let recipient ← issue (.touch beneficiary)
  let balance := (← issue (.inspect (← context).owner)).value
  charge (5000 + (if recipient.warm then 0 else 2600) +
    (if balance != 0 && recipient.dead then 25000 else 0))
  perform (.destroy beneficiary)
  finish .success []

end ZkEvm.EVM
