import ZkEvm.EVM.Backend.Bank

/-! Command expansion. These operations construct local scripts; their
semantics is checked independently against the EVM handler below. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Action

def view : Source → Action View
  | .memory range => do return View.freeze (← load .memory) range.offset range.size
  | .activeCode => do return View.code (← load .image)
  | .calldata => load .calldata
  | .returnData => load .returnData
  | .code id => do return View.code ((← load .codes).get id).code
  | .empty => pure {}

def pushWord (stack : Array Word) (value : Word) : Action Bool := do
  if stack.size < 1024 then
    save .stack (stack.push value)
    return true
  return false

def storeFrame (frame : Frame) : Action Unit := do
  save .context frame.context
  save .image frame.image
  save .calldata frame.calldata
  save .stack frame.stack
  save .memory frame.memory
  save .returnData frame.returnData

def enter (context : Context) (input : Range) (registers : Registers) (resume : Resume) :
    Action Unit := do
  let frame : Frame := ⟨← load .context, ← load .image, ← load .calldata,
    ← load .stack, ← load .memory, ← load .returnData⟩
  let data := View.freeze frame.memory input.offset input.size
  let parent : Parent := ⟨frame, ⟨registers, resume⟩, (← load .trail).count⟩
  save .parents ((← load .parents).push parent)
  match resume with
  | .call .. => storeFrame {context, image := ((← load .codes).get context.code).code, calldata := data}
  | .create _ => storeFrame {context, image := .load data.bytes}

def leave (commit : Bool) (output : Source) : Action Unit := do
  let data ← view output
  let parents ← load .parents
  match parents.back? with
  | none =>
    save .returnData data
    unless commit do save .journal (← load .root)
  | some parent =>
    let trail ← load .trail
    let journal ← load .journal
    let restored := if commit then (trail, journal)
      else rewind (trail.count - parent.mark) trail journal
    save .parents parents.pop
    storeFrame {parent.frame with returnData := data}
    save .trail (if parents.size == 1 then {} else restored.1)
    save .journal restored.2

def record (undo : Undo) : Action Unit := do
  unless (← load .parents).isEmpty do save .trail ((← load .trail).push undo)

def changeAccount (target : Address) (change : Account → Account) : Action Unit := do
  let journal ← load .journal
  let prior := journal.world.get? target
  record (.account target prior)
  save .journal {journal with world := journal.world.insert target (change (prior.getD default))}

def transfer (sender target : Address) (amount : Word) : Action Unit := do
  if amount == 0 || sender == target then return
  changeAccount sender fun account => {account with balance := account.balance - amount}
  changeAccount target fun account => {account with balance := account.balance + amount}

def destroy (beneficiary : Address) : Action Unit := do
  let owner := (← load .context).owner
  let journal ← load .journal
  transfer owner beneficiary (journal.world.getD owner default).balance
  unless journal.created.contains owner do return
  changeAccount owner fun current => {current with balance := 0}
  let cleared ← load .journal
  if cleared.destroyed.contains owner then return
  record (.destroyed owner)
  save .journal {cleared with destroyed := cleared.destroyed.insert owner}

def inspect (target : Address) : Action Metadata := do
  let journal ← load .journal
  return metadata (← load .codes) (journal.world.getD target default)
    (journal.warmAccounts.contains target)

def sload (key : Key) : Action (Word × Bool) := do
  let journal ← load .journal
  let current := (journal.world.getD key.owner default).storage.getD key.slot 0
  if journal.warmSlots.contains key then return (current, true)
  record (.coldSlot key)
  save .journal {journal with warmSlots := journal.warmSlots.insert key}
  return (current, false)

def expand (crypto : Primitives) : (command : Command) → Action (Reply command)
  | .context => load .context
  | .fetch offset => do return (← load .image).fetch offset
  | .immediate offset width => do return decode ((← load .image).slice offset width.val)
  | .depth => do return ⟨min 1024 (← load .parents).size, by omega⟩
  | .environment opcode index => do return environmentWord (← load .environment) opcode index
  | .pop => do
    let stack : Array Word ← load .stack
    save .stack stack.pop
    return stack.back?
  | .push value => do pushWord (← load .stack) value
  | .dup index => do
    let stack : Array Word ← load .stack
    if inside : index < stack.size then
      pushWord stack (stack[stack.size - 1 - index]'(by omega))
    else return false
  | .swap index => do
    let stack : Array Word ← load .stack
    if inside : index < stack.size then
      save .stack (stack.swap (stack.size - 1) (stack.size - 1 - index) (by omega) (by omega))
      return true
    else return false
  | .size source => do return (← view source).size
  | .read source index => do return (← view source).window index
  | .write offset value single => do
    let memory ← load .memory
    save .memory (if single then Memory.write memory offset (value <<< 248) 1
      else Memory.write memory offset value)
  | .copy source index destination size => do
    let data ← view source
    save .memory (data.copy index (← load .memory) destination size)
  | .clearReturnData => save .returnData {}
  | .inspect target => inspect target
  | .touch target => do
    let info ← inspect target
    if info.warm then return info
    let journal ← load .journal
    record (.cold target)
    save .journal {journal with warmAccounts := journal.warmAccounts.insert target}
    return info
  | .sload key => do sload ⟨(← load .context).owner, key⟩
  | .slot key => do
    let owner := (← load .context).owner
    let original := ((← load .original).getD owner default).storage.getD key 0
    let (current, warm) ← sload ⟨owner, key⟩
    return ⟨current, original, warm⟩
  | .save key value refund => do
    changeAccount (← load .context).owner fun account =>
      let storage := if value == 0 then account.storage.erase key else account.storage.insert key value
      {account with storage}
    if refund == 0 then return
    let journal ← load .journal
    record (.refund refund)
    save .journal {journal with refund := journal.refund + refund}
  | .tload key => do
    let owner := (← load .context).owner
    return (← load .journal).transient.getD ⟨owner, key⟩ 0
  | .tstore key value => do
    let slot : Key := ⟨(← load .context).owner, key⟩
    let journal ← load .journal
    record (.transient slot (journal.transient.get? slot))
    save .journal {journal with transient := journal.transient.insert slot value}
  | .log topics range => do
    let entry : Log := ⟨(← load .context).owner, topics, ← view (.memory range)⟩
    let journal ← load .journal
    record .log
    save .journal {journal with logs := journal.logs.push entry}
  | .hash range => do return crypto.keccak (← view (.memory range)).bytes
  | .native target gas => do
    match crypto.precompile target (← load .calldata) gas with
    | none => return none
    | some (cost, data) =>
      save .returnData data
      return some (cost, data.size)
  | .increment => do
    changeAccount (← load .context).owner fun current => {current with nonce := current.nonce + 1}
  | .initAccount target => do
    let journal ← load .journal
    changeAccount target fun old => {nonce := 1, balance := old.balance}
    if journal.created.contains target then return
    let initialized ← load .journal
    record (.created target)
    save .journal {initialized with created := journal.created.insert target}
  | .loadCode source => do
    let data ← view source
    let (id, codes) := (← load .codes).intern crypto data.bytes
    save .codes codes
    return id
  | .deploy id => do changeAccount (← load .context).owner fun current => {current with code := id}
  | .transfer target amount => do
    let sender := (← load .parents).back?.map (fun parent => parent.frame.context.owner)
    transfer (sender.getD (← load .context).owner) target amount
  | .destroy beneficiary => destroy beneficiary
  | .enter context input registers resume => enter context input registers resume
  | .parent => do
    match (← load .parents).back? with
    | some parent => return .suspended parent.continuation
    | none => return .root (match ← load .mode with | .initcode => true | _ => false)
  | .leave commit output => leave commit output

end ZkEvm.EVM.Backend
