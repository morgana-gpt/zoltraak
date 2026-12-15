import ZkEvm.EVM.Roots.Trie
import ZkEvm.EVM.Roots.Replay

/-! The transaction input contains no world, code catalogue, storage map
or other private history. The boundary follows transaction admission. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar

structure Transaction where
  initialRoot : Word
  environment : Environment
  sender : Address
  target : Address
  amount : Word
  gas : Nat
  data : Array UInt8
  creation : Bool := false
  warmAccounts : Std.TreeSet Address := {}
  warmSlots : Std.TreeSet Key := {}

def openAccount (hash : Hash) (root : Word) (owner : Address) : Proof (Option Account) := do
  let some encoded ← lookup hash root (accountPath hash owner) | return none
  return some (← requireSome (accountValue encoded))

def openSlot (hash : Hash) (root : Word) (key : Word) : Proof (Option Word) := do
  let some encoded ← lookup hash root (slotPath hash key) | return none
  return some (← requireSome (storageValue encoded))

/-- Empty code uses ID zero. Old code IDs are intrinsic to their hashes,
so the order of a private catalogue cannot change dispatch or allocation. -/
def codeId (hash : Hash) (digest : Word) : Nat := if digest == hash [] then 0 else digest.toNat + 1
def initId : Nat := 2 ^ 256 + 1

def openCode (hash : Hash) (tx : Transaction) (id : Nat) : Proof Bytes := do
  if id == 0 then return []
  if id == initId && tx.creation then return tx.data.toList
  check (id < initId)
  let bytes ← request (word (id - 1))
  check (!bytes.isEmpty && codeId hash (word (id - 1)) == id)
  return bytes

def toHeader (hash : Hash) (account : Account) : Header :=
  let nonempty := account.storageRoot != emptyRoot hash
  {nonce := account.nonce, balance := account.balance, code := codeId hash account.codeHash,
   occupiedSlots := if nonempty then 1 else 0, sparse := nonempty}

def originalHeader (hash : Hash) (tx : Transaction) (owner : Address) : Proof (Option Header) := do
  return (← openAccount hash tx.initialRoot owner).map (toHeader hash)

def storageRoot (hash : Hash) (tx : Transaction) (owner : Address) : Proof Word := do
  let some account ← openAccount hash tx.initialRoot owner | return emptyRoot hash
  return account.storageRoot

/-- Only queried by the exceptional zero-nonce, code-free SSTORE path.
The division into leaves follows authenticated child references. -/
private def leafCount : Nat → Node → Proof Nat
  | 0, _ => .reject
  | _ + 1, .empty => pure 0
  | _ + 1, .leaf .. => pure 1
  | fuel + 1, .extension _ ref => do leafCount fuel (← openChild ref)
  | fuel + 1, .branch fields => do
    let counts ← fields.mapM fun ref => do leafCount fuel (← openChild ref)
    return counts.sum

structure Boot where
  entry : Control
  context : Context
  sender : Option Header
  target : Option Header

private def resolve (hash : Hash) (tx : Transaction) (id : Nat) : Proof (Dispatch × Image) := do
  if tx.creation then return (.entry, ⟨initId, tx.data.size⟩)
  if nativeAddress tx.target then return (.native tx.target, ⟨0, 0⟩)
  let bytes ← openCode hash tx id
  let some destination := delegation bytes | return (.entry, ⟨id, bytes.length⟩)
  let account ← originalHeader hash tx destination
  let code := (account.getD {}).code
  return (.entry, ⟨code, (← openCode hash tx code).length⟩)

def boot (hash : Hash) (tx : Transaction) : Proof Boot := do
  let target ← originalHeader hash tx tx.target
  let account := target.getD {}
  let (dispatch, image) ← resolve hash tx account.code
  let context : Context := {owner := tx.target, caller := tx.sender, value := tx.amount,
                            code := if tx.creation then 0 else image.id}
  let cursor : Cursor := {active := {image}, fresh := initId + 1, creation := tx.creation}
  let entry := Scalar.initial ⟨dispatch, {gas := tx.gas}⟩ cursor
  if tx.creation then
    check (account.nonce == 0 && account.code == 0 && account.occupiedSlots == 0)
  let live := if tx.creation then some ({nonce := 1, balance := account.balance, generation := initId} : Header)
              else target
  if tx.amount == 0 then return ⟨entry, context, none, live⟩
  let sender := (← originalHeader hash tx tx.sender).getD {}
  check (tx.amount ≤ sender.balance)
  if tx.sender == tx.target then return ⟨entry, context, some sender, live⟩
  check (account.balance.toNat + tx.amount.toNat < 2^256)
  return ⟨entry, context, some {sender with balance := sender.balance - tx.amount},
          some {live.getD {} with balance := account.balance + tx.amount}⟩

/-- Only the root participants can differ from the input trie at entry.
The outer option distinguishes no override from a known absent account. -/
def atEntry (tx : Transaction) (setup : Boot) (owner : Address) : Option (Option Header) :=
  if owner == tx.target then some setup.target
  else if owner == tx.sender && tx.amount != 0 then some setup.sender
  else none

/-- A projection is applied after the shared authenticated read. All words
of an image use the same code index. Original and current slot values
have separate projections of a single opening. -/
inductive Demand where
  | immediate (value : Value)
  | image (id : Nat) (project : LoadedCode → Value)
  | account (owner : Address) (project : Option Account → Value)
  | slot (owner : Address) (key : Word) (project : Option Word → Value)
  | cardinality (owner : Address)

def openImage (hash : Hash) (tx : Transaction) (id : Nat) : Proof LoadedCode := do
  return LoadedCode.load (← openCode hash tx id)

def baseRoot (hash : Hash) (account : Option Account) :=
  (account.map Account.storageRoot).getD (emptyRoot hash)

def Demand.read (hash : Hash) (tx : Transaction) : Demand → Proof Value
  | .immediate data => pure data
  | .image id project => do return project (← openImage hash tx id)
  | .account owner project => do return project (← openAccount hash tx.initialRoot owner)
  | .slot owner key project => do
    let account ← openAccount hash tx.initialRoot owner
    return project (← openSlot hash (baseRoot hash account) key)
  | .cardinality owner => do
    let root ← storageRoot hash tx owner
    return .state (.count (← leafCount 65 (← openRoot hash root)))

def headerValue (account : Option Header) : Value :=
  encodeDatum ((account.map Datum.header).getD .empty)

def locationDemand (hash : Hash) (tx : Transaction) (setup : Boot) : Location → Demand
  | .account owner =>
    match atEntry tx setup owner with
    | some current => .immediate (headerValue current)
    | none => .account owner fun data => headerValue (data.map (toHeader hash))
  | .slot owner 0 key => .slot owner key fun data => encodeDatum ((data.map Datum.word).getD .empty)
  | .slot .. | .destroyed _ => .immediate .zero
  | .warm owner => .immediate (encodeDatum (marker (tx.warmAccounts.contains owner)))
  | .warmSlot owner key => .immediate (encodeDatum (marker (tx.warmSlots.contains ⟨owner, key⟩)))
  | .created owner => .immediate (encodeDatum (marker (tx.creation && owner == tx.target)))
  | .transient .. => .immediate (.state (.word 0))
  | .refund | .logs => .immediate (.state (.count 0))

def oldImage (id : Nat) (project : LoadedCode → Value) : Demand :=
  if id > initId then .immediate .zero else .image id project

def demand (hash : Hash) (tx : Transaction) (setup : Boot) : Cell → Demand
  | .state key => locationDemand hash tx setup key
  | .original owner key => .slot owner key fun data => .word (data.getD 0)
  | .cardinality owner => .cardinality owner
  | .environment opcode index => .immediate (.word (environmentWord tx.environment opcode (word index)))
  | .context 0 => .immediate (.context setup.context)
  | .calldata 0 => .immediate (.slice ⟨.input 0, 0, if tx.creation then 0 else tx.data.size⟩)
  | .block (.input 0) index =>
    .immediate (.word (if tx.creation then 0 else packed (fun i => tx.data[i]?.getD 0) index))
  | .block (.code id) index => oldImage id fun code => .word (packed code.read index)
  | .starts id index => oldImage id fun code => .word (packed code.fetch index)
  | .metadata id => oldImage id fun code =>
    let digest := if id == 0 || id == initId then hash code.bytes else word (id - 1)
    .code ⟨code.entries.size, digest, delegation code.bytes⟩
  | _ => .immediate .zero

def openCell (hash : Hash) (tx : Transaction) (setup : Boot) (cell : Cell) : Proof Value :=
  (demand hash tx setup cell).read hash tx

end ZkEvm.EVM.Roots
