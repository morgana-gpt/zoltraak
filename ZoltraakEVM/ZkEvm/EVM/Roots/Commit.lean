import ZkEvm.EVM.Roots.Delta

/-! Commit the final live generation of each affected account. Rollback,
read-only openings and redundant writes need no trie update. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar

structure AccountUpdate where
  account : Option Datum := none
  destroyed : Bool := false
  slots : List (Nat × Word × Datum) := []
  deriving Inhabited

abbrev Batch := Std.TreeMap Address AccountUpdate

def collect (batch : Batch) (entry : Write) : Batch :=
  let current := batch.getD entry.owner {}
  batch.insert entry.owner (match entry.field with
    | .account => {current with account := some entry.value}
    | .destroyed => {current with destroyed := amount entry.value != 0}
    | .slot generation key => {current with slots := (generation, key, entry.value) :: current.slots})

/-- The scalar execution starts after the reversible transfer and any
root creation. Their account edits must be included even on an immediate STOP. -/
def pending (tx : Transaction) : Batch := Id.run do
  let mut batch : Batch := {}
  if tx.creation then batch := batch.insert tx.target {}
  if tx.amount != 0 && tx.sender != tx.target then
    batch := (batch.insert tx.sender {}).insert tx.target {}
  return batch

def slotEdits (hash : Hash) (generation : Nat) (changes : AccountUpdate) : List Edit :=
  changes.slots.filterMap fun (version, key, data) =>
    if version != generation then none else
    let value := amount data
    let encoded := if value == 0 then none else some (Item.data (significant value)).bytes
    some ⟨slotPath hash key, encoded⟩

def digest : Value → Option Word
  | .code info => some info.digest
  | _ => none

/-- Deployed code metadata is produced by the scalar indexing job.
Unused declarations cannot introduce a digest. -/
def deployed (boundary : Boundary) (id : Nat) : Option Word :=
  let initial := digest (boundary.initial (.metadata id))
  let finalValue := digest (boundary.finalMap (.metadata id))
  if initial == finalValue then none else finalValue

theorem deployed_eq {left right : Boundary} (same : SameChanges left right) :
    deployed left = deployed right := by
  funext id
  unfold deployed
  rcases same (.metadata id) with ⟨a, b⟩ | ⟨a, b⟩ <;> simp [a, b]

def committedCode (hash : Hash) (created : Nat → Option Word) (id : Nat) : Proof Word := do
  if id == 0 then return hash []
  if id < initId then return word (id - 1)
  requireSome (created id)

/-- Recover the original storage root together with the header. A fresh
generation has no dependency on the old storage trie. -/
def accountBase (hash : Hash) (tx : Transaction) (setup : Boot) (owner : Address)
    (change : Option Datum) : Proof (Option Header × Word) := do
  let current ← match change with
    | some (.header data) => pure (some (some data))
    | some .empty => pure (some none)
    | some _ => .reject
    | none => pure (atEntry tx setup owner)
  match current with
  | some none => return (none, emptyRoot hash)
  | some (some data) =>
    if data.generation != 0 then return (some data, emptyRoot hash)
    return (some data, ← storageRoot hash tx owner)
  | none =>
    let prior ← openAccount hash tx.initialRoot owner
    return (prior.map (toHeader hash), baseRoot hash prior)

def accountEdit (hash : Hash) (tx : Transaction) (setup : Boot) (created : Nat → Option Word)
    (owner : Address) (changes : AccountUpdate) : Proof Edit := do
  let path := accountPath hash owner
  if changes.destroyed then return ⟨path, none⟩
  let (some account, base) ← accountBase hash tx setup owner changes.account | return ⟨path, none⟩
  check (account.nonce < 2^64)
  let root ← update hash base (slotEdits hash account.generation changes)
  let code ← committedCode hash created account.code
  let finalAccount : Account := ⟨account.nonce, account.balance, root, code⟩
  return ⟨path, some finalAccount.bytes⟩

def commit (hash : Hash) (tx : Transaction) (setup : Boot) (result : Result)
    (boundary : Boundary) : Proof Word := do
  if result.status != .success then return tx.initialRoot
  let batch := (ordered boundary).foldl collect (pending tx)
  let edits ← batch.toList.mapM fun (owner, changes) =>
    accountEdit hash tx setup (deployed boundary) owner changes
  update hash tx.initialRoot edits

theorem commit_eq {left right : Boundary} (same : SameChanges left right)
    (hash : Hash) (tx : Transaction) (setup : Boot) (result : Result) :
    commit hash tx setup result left = commit hash tx setup result right := by
  unfold commit
  rw [ordered_eq same, deployed_eq same]

theorem unsuccessful (hash : Hash) (tx : Transaction) (setup : Boot)
    (result : Result) (boundary : Boundary) (failed : result.status ≠ .success) :
    commit hash tx setup result boundary = pure tx.initialRoot := by
  rcases result with ⟨_ | _ | _, _, _⟩ <;> first | rfl | exact (failed rfl).elim

theorem readOnly (hash : Hash) (tx : Transaction) (setup : Boot) (result : Result)
    (boundary : Boundary) (call : tx.creation = false) (zero : tx.amount = 0)
    (nothing : changes boundary = []) :
    commit hash tx setup result boundary = pure tx.initialRoot := by
  have empty : ordered boundary = [] := by simp [ordered, nothing]
  have noTransfer : pending tx = {} := by simp [pending, call, zero]
  unfold commit
  rw [empty, noTransfer]
  cases result with
  | mk status _ _ => cases status <;> rfl

end ZkEvm.EVM.Roots
