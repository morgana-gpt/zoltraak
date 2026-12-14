import ZkEvm.EVM.Memory

set_option autoImplicit false
namespace ZkEvm.EVM

structure Primitives where
  keccak : Bytes → Word
  precompile : Address → View → Nat → Option (Nat × View)

abbrev CodeId := Nat

structure CodeImage where
  code : LoadedCode
  digest : Word
  delegate : Option Address

def delegation : Bytes → Option Address
  | 0xef :: 1 :: 0 :: destination =>
    if destination.length == 20 then some (address (decode destination)) else none
  | _ => none

/-- Code identifiers are local to this pool. Equality of hashes alone never
aliases two byte strings. Identifier zero denotes the empty image. -/
structure CodeBook where
  empty : CodeImage
  images : Std.TreeMap CodeId CodeImage := {}
  ids : Std.HashMap (Array UInt8) CodeId := {}

namespace CodeBook

def init (crypto : Primitives) : CodeBook :=
  {empty := ⟨.load [], crypto.keccak [], none⟩}

def get (book : CodeBook) (id : CodeId) : CodeImage := book.images.getD id book.empty

def intern (book : CodeBook) (crypto : Primitives) (bytes : Bytes) : CodeId × CodeBook := Id.run do
  if bytes.isEmpty then return (0, book)
  let key := bytes.toArray
  if let some id := book.ids[key]? then return (id, book)
  let id := book.images.size + 1
  let image := CodeImage.mk (.load bytes) (crypto.keccak bytes) (delegation bytes)
  return (id, {book with images := book.images.insert id image, ids := book.ids.insert key id})

end CodeBook

abbrev Slots := Std.TreeMap Word Word

structure Account where
  nonce : Nat := 0
  balance : Word := 0
  code : CodeId := 0
  storage : Slots := {}
  deriving Inhabited

abbrev World := Std.TreeMap Address Account

structure Metadata where
  nonce : Nat
  balance : Word
  code : CodeId
  length : Nat
  digest : Word
  delegate : Option Address
  dead : Bool
  occupied : Bool
  warm : Bool

def metadata (book : CodeBook) (account : Account) (warm : Bool) : Metadata :=
  let image := book.get account.code
  let occupied := account.nonce != 0 || !image.code.entries.isEmpty
  { nonce := account.nonce, balance := account.balance, code := account.code
    length := image.code.entries.size, digest := image.digest, delegate := image.delegate
    dead := !occupied && account.balance == 0, occupied := occupied || !account.storage.isEmpty, warm }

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
  blockHashes : Std.TreeMap Nat Word := {}

structure Context where
  owner : Address
  caller : Address
  value : Word := 0
  static : Bool := false
  code : CodeId := 0
  deriving Inhabited

structure Range where
  offset : Nat
  size : Nat
  deriving Repr, Inhabited

inductive Source where
  | memory (range : Range)
  | calldata | returnData | activeCode
  | code (id : CodeId)
  | empty

structure Log where
  owner : Address
  topics : List Word
  data : View

structure Key where
  owner : Address
  slot : Word
  deriving Ord

structure Journal where
  world : World := {}
  warmAccounts : Std.TreeSet Address := {}
  warmSlots : Std.TreeSet Key := {}
  transient : Std.TreeMap Key Word := {}
  logs : Array Log := #[]
  refund : Int := 0
  created : Std.TreeSet Address := {}
  destroyed : Std.TreeSet Address := {}

/-- A saved account contains a persistent storage root. Warm and lifecycle
entries are recorded only for newly inserted keys. -/
inductive Undo where
  | account (target : Address) (prior : Option Account)
  | cold (target : Address)
  | coldSlot (key : Key)
  | transient (key : Key) (prior : Option Word)
  | log
  | refund (delta : Int)
  | created (target : Address)
  | destroyed (target : Address)

def Undo.apply (entry : Undo) (state : Journal) : Journal :=
  match entry with
  | .account target prior => {state with world := state.world.alter target (fun _ => prior)}
  | .cold target => {state with warmAccounts := state.warmAccounts.erase target}
  | .coldSlot key => {state with warmSlots := state.warmSlots.erase key}
  | .transient key prior => {state with transient := state.transient.alter key (fun _ => prior)}
  | .log => {state with logs := state.logs.pop}
  | .refund delta => {state with refund := state.refund - delta}
  | .created target => {state with created := state.created.erase target}
  | .destroyed target => {state with destroyed := state.destroyed.erase target}

structure Trail where
  count : Nat := 0
  entries : List Undo := []

def Trail.push (trail : Trail) (entry : Undo) : Trail :=
  ⟨trail.count + 1, entry :: trail.entries⟩

def rewind : Nat → Trail → Journal → Trail × Journal
  | 0, trail, state => (trail, state)
  | _ + 1, ⟨_, []⟩, state => ({}, state)
  | remaining + 1, ⟨count, entry :: rest⟩, state =>
    rewind remaining ⟨count - 1, rest⟩ (entry.apply state)

theorem rewind_count (count : Nat) (trail : Trail) (state : Journal)
    (consistent : trail.entries.length = trail.count) :
    (rewind count trail state).1.count = trail.count - count := by
  induction count generalizing trail state with
  | zero => rfl
  | succ remaining smaller =>
    rcases trail with ⟨length, _ | ⟨entry, rest⟩⟩
    · change 0 = length at consistent
      simp [rewind, ← consistent]
    · simp only [List.length_cons] at consistent
      rw [rewind, smaller _ _ (by simp; omega)]
      simp
      omega

theorem rewind_push (trail : Trail) (entry : Undo) (state : Journal) (remaining : Nat) :
    rewind (remaining + 1) (trail.push entry) state =
      rewind remaining trail (entry.apply state) := by
  cases trail
  rfl

structure Frame where
  context : Context
  image : LoadedCode
  calldata : View := {}
  stack : Array Word := #[]
  memory : Memory := {}
  returnData : View := {}

structure Registers where
  pc : Nat := 0
  gas : Nat
  words : Nat := 0
  deriving Inhabited

inductive Resume where
  | call (offset size : Nat)
  | create (target : Address)

structure Continuation where
  registers : Registers
  resume : Resume

structure Parent where
  frame : Frame
  continuation : Continuation
  mark : Nat

inductive EntryMode where
  | code
  | precompile (target : Address)
  | initcode

structure Store where
  environment : Environment
  original : World
  root : Journal
  journal : Journal
  codes : CodeBook
  frame : Frame
  parents : Array Parent := #[]
  trail : Trail := {}
  mode : EntryMode := .code

def Store.view (store : Store) : Source → View
  | .memory range => .freeze store.frame.memory range.offset range.size
  | .activeCode => .code store.frame.image
  | .calldata => store.frame.calldata
  | .returnData => store.frame.returnData
  | .code id => .code (store.codes.get id).code
  | .empty => {}

def Store.record (store : Store) (entry : Undo) : Store :=
  if store.parents.isEmpty then store else {store with trail := store.trail.push entry}

def Store.modify (store : Store) (target : Address) (change : Account → Account) : Store :=
  let world := store.journal.world
  let prior := world.get? target
  let next := change (prior.getD default)
  {store.record (.account target prior) with
    journal := {store.journal with world := world.insert target next}}

def Store.transfer (store : Store) (sender target : Address) (amount : Word) : Store :=
  if amount == 0 || sender == target then store else
  let debited := store.modify sender fun account => {account with balance := account.balance - amount}
  debited.modify target fun account => {account with balance := account.balance + amount}

def Store.leave (store : Store) (commit : Bool) (output : Source) : Store :=
  let data := store.view output
  match store.parents.back? with
  | none => {store with
      frame := {store.frame with returnData := data}
      journal := if commit then store.journal else store.root}
  | some parent =>
    let (trail, journal) := if commit then (store.trail, store.journal)
      else rewind (store.trail.count - parent.mark) store.trail store.journal
    {store with
      parents := store.parents.pop
      frame := {parent.frame with returnData := data}
      trail := if store.parents.size == 1 then {} else trail
      journal}

theorem Store.leave_output (store : Store) (commit : Bool) (output : Source) :
    (store.leave commit output).frame.returnData = store.view output := by
  unfold leave
  split <;> rfl

inductive Status where
  | success | revert | fault
  deriving BEq, Repr

structure Result where
  status : Status
  gas : Nat
  size : Nat
  deriving Repr

end ZkEvm.EVM
