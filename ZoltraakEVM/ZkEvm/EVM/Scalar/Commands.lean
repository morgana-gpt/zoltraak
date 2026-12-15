import ZkEvm.EVM.Scalar.Journal
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

/-! Replies are the only opcode-local values retained across a suspension.
The opcode body reconstructs its continuation without reissuing effects. -/
inductive Atom where
  | unit
  | context (data : Context)
  | depth (value : Fin 1025)
  | word (data : Word)
  | byte (data : UInt8)
  | popped (data : Option Word)
  | flag (data : Bool)
  | number (data : Nat)
  | metadata (data : Metadata)
  | loaded (data : Word × Bool)
  | slot (data : Slot)
  | native (result : Option (Nat × Nat))
  | caller (data : Caller)

def answer : (command : Command) → Atom → Option (Reply command)
  | .context, .context data => some data
  | .depth, .depth value => some value
  | .environment .., .word value | .read .., .word value | .immediate .., .word value
  | .hash .., .word value | .tload .., .word value => some value
  | .fetch .., .byte value => some value
  | .pop, .popped value => some value
  | .push .., .flag value | .dup .., .flag value | .swap .., .flag value => some value
  | .size .., .number value | .loadCode .., .number value => some value
  | .inspect .., .metadata data | .touch .., .metadata data => some data
  | .sload .., .loaded data => some data
  | .slot .., .slot data => some data
  | .native .., .native data => some data
  | .parent, .caller data => some data
  | .write .., .unit | .copy .., .unit | .clearReturnData, .unit | .save .., .unit
  | .tstore .., .unit | .log .., .unit | .increment, .unit | .initAccount .., .unit
  | .deploy .., .unit | .transfer .., .unit | .destroy .., .unit | .enter .., .unit
  | .leave .., .unit => some ()
  | _, _ => none

inductive Job where
  | copy (plan : Copy) (result : Atom)
  | rewind (mark : Nat)
  | index (id skip : Nat) (state : Stream) (result : Atom)
  | hash (state : Stream)
  | native (target : Address) (gas : Nat) (state : Stream)

inductive Progress where
  | done (value : Atom)
  | more (job : Job)

def nextCopy (plan : Copy) (result : Atom := .unit) : Progress :=
  if plan.remaining == 0 then .done result else .more (.copy plan result)

def nextRewind (mark : Nat) : M Progress := do
  if (← get).trail < mark then reject
  if (← get).trail == mark then return .done .unit
  return .more (.rewind mark)

def tick (devices : Devices) : Job → M Progress
  | .copy plan result => do
    copyOne devices plan
    return nextCopy {plan with remaining := plan.remaining - 1} result
  | .rewind mark => do
    rewindOne
    nextRewind mark
  | .index id skip state result => do
    let (remaining, next) ← scanOne devices id skip state
    if next.offset < next.source.size then return .more (.index id remaining next result)
    finishImage id next
    return .done result
  | .hash state => do
    if state.offset ≥ state.source.size then return .done (.word (Keccak.finish state.sponge))
    let next := absorb state (← window devices state.source state.offset)
    if next.offset < next.source.size then return .more (.hash next)
    return .done (.word (Keccak.finish next.sponge))
  | .native target gas state => do
    if state.offset < state.source.size then
      let value ← window devices state.source state.offset
      return .more (.native target gas (nativeAbsorb devices state value))
    let some (cost, id, size) := devices.native state.handle target gas
      | return .done (.native none)
    write (.output (← get).active.id) (.slice ⟨.native id, 0, size⟩)
    return .done (.native (some (cost, size)))

def enter (_devices : Devices) (context : Context) (input : Range)
    (registers : Registers) (resume : Resume) : M Progress := do
  let caller ← get
  let data ← view (.memory input)
  let id ← fresh
  let depth := caller.depth + 1
  write (.parent depth) (.saved ⟨caller.active, ⟨registers, resume⟩, caller.trail⟩)
  write (.context id) (.context context)
  match resume with
  | .call .. =>
    let image : Image := ⟨context.code, (← info context.code).size⟩
    write (.calldata id) (.slice data)
    modify fun cursor => {cursor with depth, active := {id, image}}
    return .done .unit
  | .create _ =>
    let image : Image := ⟨id, data.size⟩
    modify fun cursor => {cursor with depth, active := {id, image}}
    if data.size == 0 then return .done .unit
    return .more (.index id 0 (stream data) .unit)

def leave (commit : Bool) (output : Source) : M Progress := do
  let data ← view output
  let depth := (← get).depth
  let mut mark := 0
  if depth > 0 then
    let saved ← parent
    mark := saved.mark
    modify fun cursor => {cursor with active := saved.active, depth := depth - 1}
  write (.output (← get).active.id) (.slice data)
  if !commit then nextRewind mark
  else
    if depth ≤ 1 then modify fun cursor => {cursor with trail := 0}
    return .done .unit

def start (devices : Devices) : Command → M Progress
  | .context => do return .done (.context (← current))
  | .depth => do return .done (.depth ⟨min 1024 (← get).depth, by omega⟩)
  | .environment opcode index => do
    if opcode == 0x40 then
      let number := (← readWord (.environment 0x43 0)).toNat
      if index.toNat ≥ number || number - index.toNat > 256 then return .done (.word 0)
    return .done (.word (← readWord (.environment opcode index.toNat)))
  | .fetch offset => do return .done (.byte (← fetch offset))
  | .immediate offset width => do
    let value ← window devices (imageSlice (← get).active.image) offset width.val
    return .done (.word (value >>> (8 * (32 - width.val))))
  | .pop => do return .done (.popped (← pop))
  | .push value => do return .done (.flag (← push value))
  | .dup index => do return .done (.flag (← dup index))
  | .swap index => do return .done (.flag (← swap index))
  | .size source => do return .done (.number (← view source).size)
  | .read source index => do return .done (.word (← window devices (← view source) index))
  | .write offset value single => do
    storeWord offset value single
    return .done .unit
  | .copy source index destination size => do
    return nextCopy (copyPlan (← view source) index (.ram (← get).active.id) destination size)
  | .clearReturnData => do
    write (.output (← get).active.id) .zero
    return .done .unit
  | .inspect target => do return .done (.metadata (← inspect target false))
  | .touch target => do return .done (.metadata (← inspect target true))
  | .sload key => do return .done (.loaded (← sload key))
  | .slot key => do
    let (value, warm) ← sload key
    let original ← readWord (.original (← current).owner key)
    return .done (.slot ⟨value, original, warm⟩)
  | .save key value refund => do
    save key value refund
    return .done .unit
  | .tload key => do
    let data ← lookup (.transient (← current).owner key)
    return .done (.word (amount data))
  | .tstore key value => do
    assign (.transient (← current).owner key) (.word value)
    return .done .unit
  | .log topics range => do return nextCopy (← log topics range)
  | .hash range => do return .more (.hash (stream (← view (.memory range))))
  | .native target gas => do
    let input ← view .calldata
    if target == 4 then
      let cost := 15 + 3 * wordsFor input.size
      if gas < cost then return .done (.native none)
      -- Materialize identity output before the caller can overwrite the input.
      let id := (← get).active.id
      write (.output id) (.slice ⟨.ram id, 0, input.size⟩)
      return nextCopy (copyPlan input 0 (.ram id) 0 input.size) (.native (some (cost, input.size)))
    if !nativeAddress target then return .done (.native none)
    return .more (.native target gas {stream input with handle := devices.start input.size})
  | .increment => do
    change (← current).owner fun account => {account with nonce := account.nonce + 1}
    return .done .unit
  | .initAccount target => do
    initAccount target
    return .done .unit
  | .loadCode source => do
    let data ← view source
    if data.size == 0 then return .done (.number 0)
    let id ← fresh
    return .more (.index id 0 (stream data) (.number id))
  | .deploy id => do
    let digest := (← info id).digest
    change (← current).owner fun account => {account with code := id, deployedHash := digest}
    return .done .unit
  | .transfer target value => do
    let sender ← if (← get).depth == 0 then current else do contextOf (← parent).active.id
    transfer sender.owner target value
    return .done .unit
  | .destroy beneficiary => do
    destroy beneficiary
    return .done .unit
  | .enter context input registers resume => enter devices context input registers resume
  | .parent => do
    if (← get).depth == 0 then return .done (.caller (.root (← get).creation))
    return .done (.caller (.suspended (← parent).continuation))
  | .leave commit output => leave commit output

end ZkEvm.EVM.Scalar
