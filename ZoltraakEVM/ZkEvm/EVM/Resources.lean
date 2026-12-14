import ZkEvm.Lowering.Driver
import ZkEvm.EVM.State

set_option autoImplicit false
namespace ZkEvm.EVM

structure Slot where
  value : Word
  original : Word
  warm : Bool

inductive Caller where
  | root (creation : Bool)
  | suspended (continuation : Continuation)

inductive Command where
  | context | depth | environment (opcode : Nat) (index : Word)
  | fetch (offset : Nat) | immediate (offset : Nat) (width : Fin 33)
  | pop | push (value : Word) | dup (index : Nat) | swap (index : Nat)
  | size (source : Source) | read (source : Source) (index : Nat)
  | write (offset : Nat) (value : Word) (single : Bool)
  | copy (source : Source) (index destination size : Nat)
  | clearReturnData
  | inspect (target : Address) | touch (target : Address)
  | sload (key : Word) | slot (key : Word) | save (key value : Word) (refund : Int)
  | tload (key : Word) | tstore (key value : Word)
  | log (topics : List Word) (range : Range)
  | hash (range : Range) | native (target : Address) (gas : Nat)
  | increment | initAccount (target : Address) | loadCode (source : Source)
  | deploy (id : CodeId)
  | transfer (target : Address) (amount : Word)
  | destroy (beneficiary : Address)
  | enter (context : Context) (input : Range) (registers : Registers) (resume : Resume)
  | parent | leave (commit : Bool) (output : Source)

def Reply : Command → Type
  | .context => Context
  | .depth => Fin 1025
  | .environment .. | .read .. | .immediate .. | .hash .. | .tload .. => Word
  | .fetch .. => UInt8
  | .pop => Option Word
  | .push .. | .dup .. | .swap .. => Bool
  | .size .. => Nat
  | .inspect .. | .touch .. => Metadata
  | .sload .. => Word × Bool
  | .slot .. => Slot
  | .native .. => Option (Nat × Nat)
  | .loadCode .. => CodeId
  | .parent => Caller
  | _ => Unit

def environmentWord (env : Environment) (opcode : Nat) (index : Word) : Word :=
  match opcode with
  | 0x32 => word env.origin.toNat
  | 0x3a => env.gasPrice
  | 0x40 => if index.toNat < env.number && env.number - index.toNat ≤ 256 then
      env.blockHashes.getD index.toNat 0 else 0
  | 0x41 => word env.coinbase.toNat
  | 0x42 => env.timestamp
  | 0x43 => word env.number
  | 0x44 => env.randomness
  | 0x45 => env.gasLimit
  | 0x46 => env.chainId
  | 0x48 => env.baseFee
  | 0x49 => env.blobs[index.toNat]?.getD 0
  | 0x4a => env.blobBaseFee
  | _ => 0

def Store.accountInfo (store : Store) (target : Address) : Metadata :=
  metadata store.codes (store.journal.world.getD target default)
    (store.journal.warmAccounts.contains target)

def Store.touch (store : Store) (target : Address) : Metadata × Store :=
  let info := store.accountInfo target
  if info.warm then (info, store) else
  (info, {store.record (.cold target) with
    journal := {store.journal with warmAccounts := store.journal.warmAccounts.insert target}})

def Store.sload (store : Store) (key : Key) : (Word × Bool) × Store :=
  let journal := store.journal
  let current := (journal.world.getD key.owner default).storage.getD key.slot 0
  if journal.warmSlots.contains key then ((current, true), store) else
  ((current, false), {store.record (.coldSlot key) with
    journal := {journal with warmSlots := journal.warmSlots.insert key}})

def Store.slot (store : Store) (key : Key) : Slot × Store :=
  let ((current, warm), after) := store.sload key
  let original := (store.original.getD key.owner default).storage.getD key.slot 0
  (⟨current, original, warm⟩, after)

def Store.save (store : Store) (key value : Word) (refund : Int) : Store :=
  let changed := store.modify store.frame.context.owner fun account =>
    let storage := if value == 0 then account.storage.erase key else account.storage.insert key value
    {account with storage}
  if refund == 0 then changed else
  {changed.record (.refund refund) with
    journal := {changed.journal with refund := changed.journal.refund + refund}}

def Store.destroy (store : Store) (beneficiary : Address) : Store :=
  let owner := store.frame.context.owner
  let paid := store.transfer owner beneficiary (store.journal.world.getD owner default).balance
  if !store.journal.created.contains owner then paid else
  let cleared := paid.modify owner fun current => {current with balance := 0}
  if cleared.journal.destroyed.contains owner then cleared else
  {cleared.record (.destroyed owner) with
    journal := {cleared.journal with destroyed := cleared.journal.destroyed.insert owner}}

def Store.enter (store : Store) (context : Context) (input : Range)
    (registers : Registers) (resume : Resume) : Store :=
  let frame : Frame := match resume with
    | .call .. => {context, image := (store.codes.get context.code).code,
                    calldata := store.view (.memory input)}
    | .create _ => {context, image := .load (store.view (.memory input)).bytes}
  {store with
    parents := store.parents.push ⟨store.frame, ⟨registers, resume⟩, store.trail.count⟩
    frame}

theorem Store.enter_calldata (store : Store) (context : Context) (input : Range)
    (registers : Registers) (offset size : Nat) :
    (store.enter context input registers (.call offset size)).frame.calldata =
      View.freeze store.frame.memory input.offset input.size := rfl

def handle (crypto : Primitives) (command : Command) (store : Store) : Reply command × Store :=
  let frame := store.frame
  let stack := frame.stack
  let owner := frame.context.owner
  let journal := store.journal
  let changeFrame := fun (next : Frame) => {store with frame := next}
  let push := fun (value : Word) => if stack.size < 1024 then
    (true, changeFrame {frame with stack := stack.push value}) else (false, store)
  match command with
  | .context => (frame.context, store)
  | .fetch offset => (frame.image.fetch offset, store)
  | .immediate offset width =>
    (decode (frame.image.slice offset width.val), store)
  | .depth => (⟨min 1024 store.parents.size, by omega⟩, store)
  | .environment opcode index => (environmentWord store.environment opcode index, store)
  | .pop => (stack.back?, changeFrame {frame with stack := stack.pop})
  | .push value => push value
  | .dup index =>
    if inside : index < stack.size then push (stack[stack.size - 1 - index]'(by omega))
    else (false, store)
  | .swap index =>
    if inside : index < stack.size then
      let next := stack.swap (stack.size - 1) (stack.size - 1 - index) (by omega) (by omega)
      (true, changeFrame {frame with stack := next})
    else (false, store)
  | .size source => ((store.view source).size, store)
  | .read source index => ((store.view source).window index, store)
  | .write offset value single =>
    let memory := if single then Memory.write frame.memory offset (value <<< 248) 1
      else Memory.write frame.memory offset value
    ((), changeFrame {frame with memory})
  | .copy source index destination size =>
    let memory := (store.view source).copy index frame.memory destination size
    ((), changeFrame {frame with memory})
  | .clearReturnData => ((), changeFrame {frame with returnData := {}})
  | .inspect target => (store.accountInfo target, store)
  | .touch target => store.touch target
  | .sload key => store.sload ⟨owner, key⟩
  | .slot key => store.slot ⟨owner, key⟩
  | .save key value refund => ((), store.save key value refund)
  | .tload key => (journal.transient.getD ⟨owner, key⟩ 0, store)
  | .tstore key value =>
    let slot : Key := ⟨owner, key⟩
    ((), {store.record (.transient slot (journal.transient.get? slot)) with
      journal := {journal with transient := journal.transient.insert slot value}})
  | .log topics range =>
    let entry : Log := ⟨owner, topics, store.view (.memory range)⟩
    ((), {store.record .log with journal := {journal with logs := journal.logs.push entry}})
  | .hash range => (crypto.keccak (store.view (.memory range)).bytes, store)
  | .native target gas =>
    match crypto.precompile target frame.calldata gas with
    | none => (none, store)
    | some (cost, data) =>
      (some (cost, data.size), changeFrame {frame with returnData := data})
  | .increment => ((), store.modify owner fun current => {current with nonce := current.nonce + 1})
  | .initAccount target =>
    let initialized := store.modify target fun old => {nonce := 1, balance := old.balance}
    if journal.created.contains target then ((), initialized) else
    ((), {initialized.record (.created target) with
      journal := {initialized.journal with created := journal.created.insert target}})
  | .loadCode source =>
    let (id, codes) := store.codes.intern crypto (store.view source).bytes
    (id, {store with codes})
  | .deploy id => ((), store.modify owner fun current => {current with code := id})
  | .transfer target amount =>
    let sender := store.parents.back?.map (fun parent => parent.frame.context.owner)
    ((), store.transfer (sender.getD owner) target amount)
  | .destroy beneficiary => ((), store.destroy beneficiary)
  | .enter context input registers resume => ((), store.enter context input registers resume)
  | .parent =>
    match store.parents.back? with
    | some parent => (.suspended parent.continuation, store)
    | none => (.root (match store.mode with | .initcode => true | _ => false), store)
  | .leave commit output => ((), store.leave commit output)

theorem fetch_jumpdest_iff (crypto : Primitives) (store : Store) (offset : Nat) :
    (handle crypto (.fetch offset) store).1 = (0x5b : UInt8) ↔
      InstructionAt store.frame.image.bytes offset 0x5b :=
  LoadedCode.jumpdest_iff _ _

end ZkEvm.EVM
