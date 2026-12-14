import ZkEvm.Lowering.Driver
import ZkEvm.EVM.Code
import Std.Data.HashMap
import Std.Data.HashSet

set_option autoImplicit false
namespace ZkEvm.EVM

abbrev Word := BitVec 256
abbrev Address := BitVec 160
abbrev Slots := Std.HashMap Word Word
abbrev Memory := Std.HashMap Nat UInt8

def word (value : Nat) : Word := .ofNat 256 value
def address (value : Word) : Address := value.truncate 160
def encode (width value : Nat) : Bytes :=
  (List.range width).reverse.map fun index => UInt8.ofNat (value >>> (8 * index))
def decode (bytes : Bytes) : Word :=
  bytes.foldl (fun value byte => value <<< 8 ||| word byte.toNat) 0

def slice (bytes : Bytes) (offset size : Nat) : Bytes :=
  let part := (bytes.drop offset).take size
  part ++ List.replicate (size - part.length) 0

def readMemory (memory : Memory) (offset size : Nat) : Bytes :=
  (List.range size).map fun index => memory.getD (offset + index) 0

def writeMemory (memory : Memory) (offset : Nat) (bytes : Bytes) : Memory :=
  bytes.zipIdx.foldl (fun result entry => result.insert (offset + entry.2) entry.1) memory

structure Account where
  nonce : Nat := 0
  balance : Word := 0
  code : LoadedCode := default
  storage : Slots := {}
  deriving Inhabited

def Account.dead (account : Account) : Bool :=
  account.nonce == 0 && account.balance == 0 && account.code.entries.isEmpty

abbrev World := Std.HashMap Address Account

structure Environment where
  origin : Address := 0
  gasPrice : Word := 0
  coinbase : Address := 0
  timestamp : Word := 0
  number : Nat := 0
  randomness : Word := 0
  gasLimit : Word := 0
  chainId : Word := 0
  baseFee : Word := 0
  blobBaseFee : Word := 0
  blobs : Array Word := #[]
  blockHash : Nat → Word := fun _ => 0

structure Context where
  owner : Address
  caller : Address
  value : Word := 0
  static : Bool := false
  code : LoadedCode := default
  calldata : Bytes := []
  deriving Inhabited

structure Log where
  owner : Address
  topics : List Word
  data : Bytes

structure Journal where
  world : World := {}
  warmAccounts : Std.HashSet Address := {}
  warmSlots : Std.HashSet (Address × Word) := {}
  transient : Std.HashMap (Address × Word) Word := {}
  logs : Array Log := #[]
  refund : Int := 0
  created : Std.HashSet Address := {}
  destroyed : Std.HashSet Address := {}

structure Frame where
  context : Context
  stack : List Word := []
  memory : Memory := {}
  returnData : Bytes := []

structure Registers where
  pc : Nat := 0
  gas : Nat
  words : Nat := 0
  deriving Inhabited

inductive Resume where
  | call (offset size : Nat)
  | create (target : Address)

structure Parent where
  frame : Frame
  registers : Registers
  resume : Resume
  checkpoint : Journal

inductive EntryMode where
  | code
  | precompile (target : Address)
  | initcode

structure Store where
  environment : Environment
  original : World
  root : Journal
  journal : Journal
  frame : Frame
  parents : List Parent := []
  mode : EntryMode := .code

inductive Status where
  | success | revert | fault
  deriving BEq, Repr

structure Result where
  status : Status
  gas : Nat
  data : Bytes
  deriving Repr

structure Primitives where
  keccak : Bytes → Word
  precompile : Address → Bytes → Nat → Option (Nat × Bytes)

inductive Command where
  | context | depth | environment (opcode : Nat) (index : Word)
  | fetch (offset : Nat) | codeSlice (offset size : Nat)
  | pop | push (value : Word) | dup (index : Nat) | swap (index : Nat)
  | read (offset size : Nat) | write (offset : Nat) (data : Bytes)
  | returnData | setReturnData (data : Bytes)
  | inspect (target : Address) | touch (target : Address)
  | slot (key : Word) | save (key value : Word) (refund : Int)
  | tload (key : Word) | tstore (key value : Word)
  | log (topics : List Word) (data : Bytes)
  | increment | initAccount (target : Address) | deploy (code : Bytes)
  | transfer (target : Address) (amount : Word)
  | destroy (beneficiary : Address)
  | enter (context : Context) (registers : Registers) (resume : Resume)
  | parent | leave (commit : Bool)

structure Reply where
  valid : Bool := true
  opcode : UInt8 := 0
  code : LoadedCode := default
  value : Word := 0
  original : Word := 0
  warm : Bool := false
  bytes : Bytes := []
  nonce : Nat := 0
  dead : Bool := false
  occupied : Bool := false
  context : Context := default
  registers : Registers := default
  resume : Option Resume := none
  rootCreation : Bool := false

def environmentWord (env : Environment) (opcode : Nat) (index : Word) : Word :=
  match opcode with
  | 0x32 => word env.origin.toNat
  | 0x3a => env.gasPrice
  | 0x40 => if index.toNat < env.number && env.number - index.toNat ≤ 256 then
      env.blockHash index.toNat else 0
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

def Journal.modify (journal : Journal) (target : Address) (change : Account → Account) : Journal :=
  { journal with world := journal.world.insert target (change (journal.world.getD target default)) }

def Journal.transfer (journal : Journal) (sender target : Address) (amount : Word) : Journal :=
  if amount == 0 || sender == target then journal else
  let debited := journal.modify sender fun account => { account with balance := account.balance - amount }
  debited.modify target fun account => { account with balance := account.balance + amount }

def handle (command : Command) (store : Store) : Reply × Store := Id.run do
  let frame := store.frame
  let stack := frame.stack
  let owner := frame.context.owner
  let journal := store.journal
  let account := journal.world.getD owner default
  let changeFrame := fun next => (({}, { store with frame := next }) : Reply × Store)
  let change := fun next => (({}, { store with journal := next }) : Reply × Store)
  let invalid : Reply × Store := ({valid := false}, store)
  match command with
  | .context => return ({context := frame.context}, store)
  | .fetch offset => return ({opcode := frame.context.code.fetch offset}, store)
  | .codeSlice offset size => return ({bytes := frame.context.code.slice offset size}, store)
  | .depth => return ({value := word store.parents.length}, store)
  | .environment opcode index => return ({value := environmentWord store.environment opcode index}, store)
  | .pop =>
    let value :: rest := stack | return invalid
    return ({value}, {store with frame := {frame with stack := rest}})
  | .push value =>
    if stack.length ≥ 1024 then return invalid
    return changeFrame {frame with stack := value :: stack}
  | .dup index =>
    let some value := stack[index]? | return invalid
    if stack.length ≥ 1024 then return invalid
    return changeFrame {frame with stack := value :: stack}
  | .swap index =>
    let some value := stack[index]? | return invalid
    let top :: rest := stack | return invalid
    return changeFrame {frame with stack := (value :: rest).set index top}
  | .read offset size => return ({bytes := readMemory frame.memory offset size}, store)
  | .write offset bytes => return changeFrame {frame with memory := writeMemory frame.memory offset bytes}
  | .returnData => return ({bytes := frame.returnData}, store)
  | .setReturnData bytes => return changeFrame {frame with returnData := bytes}
  | .inspect target | .touch target =>
    let other := journal.world.getD target default
    let after := match command with
      | .touch _ => {journal with warmAccounts := journal.warmAccounts.insert target}
      | _ => journal
    return ({value := other.balance, code := other.code, nonce := other.nonce, dead := other.dead
             occupied := other.nonce != 0 || !other.code.entries.isEmpty || !other.storage.isEmpty
             warm := journal.warmAccounts.contains target}, {store with journal := after})
  | .slot key =>
    let original := (store.original.getD owner default).storage.getD key 0
    return ({value := account.storage.getD key 0, original, warm := journal.warmSlots.contains (owner, key)},
      {store with journal := {journal with warmSlots := journal.warmSlots.insert (owner, key)}})
  | .save key value refund =>
    let slots := if value == 0 then account.storage.erase key else account.storage.insert key value
    return change {journal with
      refund := journal.refund + refund,
      world := journal.world.insert owner {account with storage := slots}}
  | .tload key => return ({value := journal.transient.getD (owner, key) 0}, store)
  | .tstore key value => return change {journal with transient := journal.transient.insert (owner, key) value}
  | .log topics data => return change {journal with logs := journal.logs.push ⟨owner, topics, data⟩}
  | .increment => return change (journal.modify owner fun current => {current with nonce := current.nonce + 1})
  | .initAccount target =>
    let initialized := journal.modify target fun old => {nonce := 1, balance := old.balance}
    return change {initialized with created := journal.created.insert target}
  | .deploy code => return change (journal.modify owner fun current => {current with code := .load code})
  | .transfer target amount =>
    let sender := match store.parents with
      | parent :: _ => parent.frame.context.owner
      | [] => owner
    return change (journal.transfer sender target amount)
  | .destroy beneficiary =>
    let paid := journal.transfer owner beneficiary account.balance
    if !journal.created.contains owner then return change paid
    let cleared := paid.modify owner fun current => {current with balance := 0}
    return change {cleared with destroyed := journal.destroyed.insert owner}
  | .enter context registers resume =>
    return ({}, {store with
                          parents := ⟨frame, registers, resume, journal⟩ :: store.parents,
                          frame := {context}})
  | .parent =>
    let parent :: _ := store.parents | return ({rootCreation := match store.mode with
      | .initcode => true
      | _ => false}, store)
    return ({registers := parent.registers, resume := some parent.resume}, store)
  | .leave commit =>
    let parent :: rest := store.parents | return change (if commit then journal else store.root)
    return ({}, {store with
                           parents := rest, frame := parent.frame,
                           journal := if commit then journal else parent.checkpoint})

theorem fetch_jumpdest_iff (store : Store) (offset : Nat) :
    (handle (.fetch offset) store).1.opcode = 0x5b ↔
      InstructionAt store.frame.context.code.bytes offset 0x5b :=
  store.frame.context.code.jumpdest_iff offset

end ZkEvm.EVM
