import ZkEvm.EVM.Fixed.Rows

/-! One pending account, one rolling storage root, one rolling state root.
No visit searches the declaration list or holds a map of pending edits. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots

abbrev K := Keccak.hash

/-- The longest RLP node is a 16-way branch with sixteen hash references
and the empty terminator. A proof segment fits three secure lookups and
two single-key edits, including the sibling heads for compression. -/
structure Segment where
  nodes : List Bytes
  count : nodes.length ≤ 512
  size : ∀ node ∈ nodes, node.length ≤ 532

def Segment.read {A : Type} (segment : Segment) (p : Proof A) : Option A :=
  verify K segment.nodes p

theorem Segment.valid {segment : Segment} {A : Type} {p : Proof A} {output}
    (run : segment.read p = some output) : Checked K segment.nodes p output :=
  verify_sound run

theorem widen {A : Type} {p : Proof A} {value left right}
    (ran : Checked K left p value) (includeAll : ∀ bytes ∈ left, bytes ∈ right) :
    Checked K right p value := by
  obtain ⟨events, localRun, checked⟩ := ran
  exact ⟨events, localRun, fun event mem =>
    ⟨includeAll _ (checked event mem).1, (checked event mem).2⟩⟩

structure Pending where
  owner : Address
  header : Option Header
  storage : Word

structure Ledger where
  root : Word
  active : Option Pending := none

def codeHash (account : Header) : Word :=
  if account.code == 0 then K []
  else if account.code < initCodeId then word (account.code - 1)
  else account.deployedHash

def flush (ledger : Ledger) : Proof Word := do
  let some current := ledger.active | return ledger.root
  let value ← match current.header with
    | none => pure none
    | some account => do
      check (account.nonce < 2^64)
      let data : Roots.Account := ⟨account.nonce, account.balance, current.storage, codeHash account⟩
      pure (some data.bytes)
  update K ledger.root [⟨accountPath K current.owner, value⟩]

def select (initialRoot : Word) (ledger : Ledger) (owner : Address) : Proof (Word × Pending) := do
  if let some current := ledger.active then
    if owner == current.owner then return (ledger.root, current)
  let root ← flush ledger
  let account ← openAccount K initialRoot owner
  return (root, ⟨owner, account.map (toHeader K), baseRoot K account⟩)

def applyWrite (initialRoot : Word) (ledger : Ledger) (row : Row) : Proof Ledger := do
  let value := payload row.2.2
  match row.1 with
  | .state (.account owner) =>
    let (root, previous) ← select initialRoot ledger owner
    match value with
    | .header data =>
      let base := if data.generation == 0 then previous.storage else emptyRoot K
      return ⟨root, some ⟨owner, some data, base⟩⟩
    | .empty => return ⟨root, some {previous with header := none}⟩
    | _ => .reject
  | .state (.destroyed owner) =>
    let (root, current) ← select initialRoot ledger owner
    check (amount value != 0)
    return ⟨root, some {current with header := none}⟩
  | .state (.slot owner generation key) =>
    let (root, current) ← select initialRoot ledger owner
    let some account := current.header | return ⟨root, some current⟩
    if generation != account.generation then return ⟨root, some current⟩
    let data := amount value
    let encoded := if data == 0 then none else some (Item.data (significant data)).bytes
    let storage ← update K current.storage [⟨slotPath K key, encoded⟩]
    return ⟨root, some {current with storage}⟩
  | _ => .reject

def commitFrom (initialRoot : Word) (ledger : Ledger) : List Row → Proof Word
  | [] => flush ledger
  | row :: rows => do
    let updated ← applyWrite initialRoot ledger row
    commitFrom initialRoot updated rows

def commit (initialRoot : Word) (result : Result) (rows : List Row) : Proof Word :=
  if result.status == .success then commitFrom initialRoot ⟨initialRoot, none⟩ (changes rows)
  else pure initialRoot

theorem commit_eq {left right} {root result} (a : Sorted left) (b : Sorted right)
    (same : SameChanges (boundary left a) (boundary right b)) :
    commit root result left = commit root result right := by
  unfold commit
  rw [same_changes a b same]

/-- Only the current row is inspected. Root failure suppresses all edits. -/
def advance (initialRoot : Word) (result : Result) (state : Ledger) (row : Row) : Proof Ledger :=
  if result.status == .success && changed row then applyWrite initialRoot state row
  else pure state

def settle (root : Word) (result : Result) (state : Ledger) : Proof Word :=
  if result.status == .success then flush state else pure root

def rest (root : Word) (result : Result) (state : Ledger) (rows : List Row) : Proof Word :=
  if result.status == .success then commitFrom root state (changes rows) else pure root

theorem advance_sound {root result state next row tail output evidence}
    (step : Checked K evidence (advance root result state row) next)
    (later : Checked K evidence (rest root result next tail) output) :
    Checked K evidence (rest root result state (row :: tail)) output := by
  unfold advance at step
  unfold rest at later ⊢
  by_cases success : result.status == .success
  · simp only [success, Bool.true_and, ite_true, changes, List.filter_cons] at step later ⊢
    split at step
    · rename_i effective
      rw [ite_eq_left effective, commitFrom]
      exact Checked.bind step later
    · rename_i unchanged
      rw [ite_eq_right unchanged, ← step.pure_eq]
      exact later
  · simp only [success] at later ⊢
    exact later

end ZkEvm.EVM.Fixed
