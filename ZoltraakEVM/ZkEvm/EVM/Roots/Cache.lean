import ZkEvm.EVM.Roots.Transaction

/-! Executable authentication. A cache hit and a fresh traversal both
return a proof of the same uncached specification. Proofs erase. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar

variable {hash : Hash} {evidence : List Bytes} {A B : Type}

theorem Checked.done (a : A) : Checked hash evidence (pure a) a :=
  ⟨[], .pure _, by simp⟩

theorem Checked.bind {first : Proof A} {next : A → Proof B} {a : A} {b : B}
    (head : Checked hash evidence first a) (tail : Checked hash evidence (next a) b) :
    Checked hash evidence (first >>= next) b := by
  obtain ⟨left, ran, ok⟩ := head
  obtain ⟨right, ran', ok'⟩ := tail
  refine ⟨left ++ right, (Script.local_bind ..).mpr ⟨_, _, _, rfl, ran, ran'⟩, ?_⟩
  intro event present
  exact (List.mem_append.mp present).elim (ok _) (ok' _)

abbrev Verified (hash : Hash) (evidence : List Bytes) (program : Proof A) :=
  {value // Checked hash evidence program value}

structure Database (hash : Hash) (evidence : List Bytes) where
  answer : Script.Handler Reply Unit
  correct : answer = oracle hash evidence

def Database.run (db : Database hash evidence) (program : Proof A) :
    Option (Verified hash evidence program) :=
  match found : (Script.run db.answer () program).map Prod.fst with
  | none => none
  | some value => some ⟨value, verify_sound (by unfold verify; rw [← db.correct]; exact found)⟩

variable {K : Type} [BEq K] [Hashable K] [LawfulBEq K] {read : K → Proof A}

structure Memo (hash : Hash) (evidence : List Bytes) (read : K → Proof A) where
  table : Std.HashMap K A := {}
  sound : ∀ key value, table[key]? = some value → Checked hash evidence (read key) value

def Memo.empty : Memo hash evidence read := {sound := by simp}

def Memo.get (db : Database hash evidence) (memo : Memo hash evidence read) (key : K) :
    Option (Verified hash evidence (read key) × Memo hash evidence read) := do
  match found : memo.table[key]? with
  | some value => return (⟨value, memo.sound key value found⟩, memo)
  | none =>
    let result ← db.run (read key)
    return (result, ⟨memo.table.insert key result.val, by
      intro other value present
      rw [Std.HashMap.getElem?_insert] at present
      split at present
      · rename_i equal
        cases eq_of_beq equal
        cases present
        exact result.property
      · exact memo.sound _ _ present⟩)

structure Cache (hash : Hash) (tx : Transaction) (evidence : List Bytes) where
  images : Memo hash evidence (openImage hash tx) := .empty
  accounts : Memo hash evidence (openAccount hash tx.initialRoot) := .empty
  slots : Memo hash evidence (fun pair : Word × Word => openSlot hash pair.1 pair.2) := .empty

variable {tx : Transaction}

def Cache.resolve (db : Database hash evidence) (cache : Cache hash tx evidence)
    (request : Demand) :
    Option (Verified hash evidence (request.read hash tx) × Cache hash tx evidence) :=
  match request with
  | .immediate data => some (⟨data, Checked.done _⟩, cache)
  | .image id project => do
    let (image, images) ← cache.images.get db id
    return (⟨project image.val, Checked.bind image.property (Checked.done _)⟩, {cache with images})
  | .account owner project => do
    let (account, accounts) ← cache.accounts.get db owner
    return (⟨project account.val, Checked.bind account.property (Checked.done _)⟩,
      {cache with accounts})
  | .slot owner key project => do
    let (account, accounts) ← cache.accounts.get db owner
    let (value, slots) ← cache.slots.get db (baseRoot hash account.val, key)
    return (⟨project value.val, Checked.bind account.property
      (Checked.bind value.property (Checked.done _))⟩, {cache with accounts, slots})
  | .cardinality owner => do
    let result ← db.run ((Demand.cardinality owner).read hash tx)
    return (result, cache)

deriving instance DecidableEq for Registers, Resume, Continuation, Context, Slice, Image, Active,
  Saved, CodeInfo, Value

def checkInitial (db : Database hash evidence) (setup : Boot) (initial : Scalar.Store)
    (cache : Cache hash tx evidence) (keys : List Cell) :
    Option (PLift (∀ key ∈ keys, Checked hash evidence (openCell hash tx setup key) (initial key))) :=
  match keys with
  | [] => some ⟨by simp⟩
  | key :: rest => do
    let (result, updated) ← cache.resolve db (demand hash tx setup key)
    if equal : result.val = initial key then
      let remaining ← checkInitial db setup initial updated rest
      return ⟨List.forall_mem_cons.mpr ⟨equal ▸ result.property, remaining.down⟩⟩
    else none

structure Authenticated (hash : Hash) (tx : Transaction) (evidence : List Bytes)
    (boundary : Boundary) (result : Result) (cursor : Cursor) where
  setup : Boot
  finalRoot : Word
  valid : Links hash tx ⟨result, finalRoot⟩ ⟨evidence, setup, boundary, cursor⟩

/-- Check the declaration endpoints and compute the only allowed entry
and post-root for this dictionary. The scalar RCS independently binds
the result, cursor and final cell values to that entry. -/
def authenticate (hash : Hash) (tx : Transaction) (evidence : List Bytes)
    (boundary : Boundary) (result : Result) (cursor : Cursor) :
    Option (Authenticated hash tx evidence boundary result cursor) := do
  let db : Database hash evidence := ⟨oracle hash evidence, rfl⟩
  let setup ← db.run (boot hash tx)
  let cells ← checkInitial db setup.val boundary.initial (tx := tx) {} boundary.keys
  let root ← db.run (commit hash tx setup.val result boundary)
  return ⟨setup.val, root.val, setup.property, cells.down, root.property⟩

end ZkEvm.EVM.Roots
