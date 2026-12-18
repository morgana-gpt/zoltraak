import ZkEvm.WordDsl.StorageContext

/-! Typed KV lifetimes. Persistent histories span the combined execution
per owner/account epoch. Transient, warmth and immutable-original histories
use a fresh transaction scope. Original snapshots read the actual persistent
history at an admitted transaction-start clock; no independent original
value is accepted. Scope initialization is uniquely authorized by channel
111, and channel 112 is an internal sorted declaration cursor.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.KvDeclarations
open StackStep

inductive PersistentInitialization where
  | factBacked | freshZero
  deriving DecidableEq

def PersistentInitialization.mode : PersistentInitialization → Nat
  | .factBacked => 0 | .freshZero => 1

inductive Family where
  | persistent (initialization : PersistentInitialization)
  | transient | warmth | original
  deriving DecidableEq

def Family.kind : Family → Nat
  | .persistent _ => 11 | .transient => 12 | .warmth => 13 | .original => 15

def Family.name : Family → String
  | .persistent .factBacked => "persistent_kv"
  | .persistent .freshZero => "fresh_zero_persistent_kv"
  | .transient => "transient_kv"
  | .warmth => "slot_warmth" | .original => "original_snapshot"

private def scopeName : Family → String
  | .persistent _ => "persistent_epoch" | _ => "transaction_scope"

private def Family.isPersistent : Family → Bool
  | .persistent _ => true | _ => false

private def owner : JournalProtocol.Owner160 :=
  ⟨word "owner_low", word "owner_middle", word "owner_high"⟩

private def scope (family : Family) : Expr := word (scopeName family)

/-- Mode zero is supplied by admitted persistent facts. Mode one must be
produced by an actual owned fresh-epoch allocation/reset transition; these
providers only consume its authority and do not establish allocation. -/
def persistentDemand (initialization : PersistentInitialization) (run : Expr)
    (owner : JournalProtocol.Owner160) (persistentEpoch initialClock finalClock : Expr) : Array Expr :=
  #[literal 111, literal 11, run] ++ owner.toArray ++
    #[persistentEpoch, initialClock, finalClock, literal initialization.mode]

def originalDemand (run : Expr) (owner : JournalProtocol.Owner160)
    (transactionScope initialClock finalClock transactionStartEpoch : Expr) : Array Expr :=
  #[literal 111, literal 15, run] ++ owner.toArray ++
    #[transactionScope, initialClock, finalClock, transactionStartEpoch]

private def demandHere (family : Family) : Array Expr :=
  match family with
  | .persistent initialization => persistentDemand initialization (word "run") owner
      (scope family) (word "initial_clock") (word "final_clock")
  | .original => originalDemand (word "run") owner (scope family)
      (word "initial_clock") (word "final_clock") (word "transaction_start_epoch")
  | .transient | .warmth =>
      #[literal 111, literal family.kind, word "run"] ++ owner.toArray ++
        #[scope family, word "initial_clock", word "final_clock", literal 0]

private def cursorFromDemand (demand : Array Expr) (seen : Expr) (previousKey : Word256) : Array Expr :=
  #[literal 112] ++ demand.extract 1 demand.size ++ #[seen] ++ previousKey.toArray

def persistentCursor (initialization : PersistentInitialization) (run : Expr)
    (owner : JournalProtocol.Owner160) (persistentEpoch initialClock finalClock seen : Expr)
    (previousKey : Word256) : Array Expr :=
  cursorFromDemand (persistentDemand initialization run owner persistentEpoch initialClock finalClock)
    seen previousKey

def originalCursor (run : Expr) (owner : JournalProtocol.Owner160)
    (transactionScope initialClock finalClock transactionStartEpoch seen : Expr)
    (previousKey : Word256) : Array Expr :=
  cursorFromDemand (originalDemand run owner transactionScope initialClock finalClock transactionStartEpoch)
    seen previousKey

def persistentFact (run : Expr) (owner : JournalProtocol.Owner160) (epoch : Expr)
    (key initialValue finalValue : Word256) : Array Expr :=
  #[literal 101, literal 3, literal 11, run] ++ owner.toArray ++ #[epoch] ++
    key.toArray ++ initialValue.toArray ++ finalValue.toArray

def warmthFact (run : Expr) (owner : JournalProtocol.Owner160) (transactionScope : Expr)
    (key : Word256) (initialWarm : Expr) : Array Expr :=
  #[literal 101, literal 3, literal 13, run] ++ owner.toArray ++ #[transactionScope] ++
    key.toArray ++ #[initialWarm]

private def record (kind : Nat) (resourceScope : Expr) (key : Word256)
    (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal kind) owner resourceScope key timestamp value

private def contextInputs (family : Family) (anchor : Bool) : Array NamedWord :=
  #[named "run" "Authorized declaration execution identifier",
    named "owner_low" "Storage owner address bits 0 through 63",
    named "owner_middle" "Storage owner address bits 64 through 127",
    named "owner_high" "Storage owner address bits 128 through 159",
    named (scopeName family) (if family.isPersistent then "Persistent account epoch, a full 64-bit word"
      else "Fresh transaction-local scope below 2^31"),
    named "initial_clock" (if family = .original then "Authorized transaction-start snapshot clock"
      else "Authorized initial history timestamp"),
    named "final_clock" "Authorized upper bound on final history timestamps"] ++
    (if family = .original then #[named "transaction_start_epoch"
      "Owner account epoch at transaction start, independent of later frame epochs"] else #[]) ++
    #[named (if anchor then "final_seen" else "seen") "Whether a preceding declaration key exists"] ++
    limbInputs (if anchor then "final_key" else "previous_key") "Previous full 256-bit declaration key"

private def cursorHere (family : Family) (seen : Expr) (previousKey : Word256) : Array Expr :=
  cursorFromDemand (demandHere family) seen previousKey

def anchor (family : Family) : Source := {
  name := s!"declare_{family.name}_anchor"
  inputs := contextInputs family true
  instructions := #[instruction "clock_interval_difference" "Initial history clock is at most the final clock"
    (.sub64 (word "final_clock") (word "initial_clock") (some false))] ++
    (if family = .original then #[instruction "snapshot_clock_difference"
      "Transaction-start snapshot clock is positive"
      (.sub64 (word "initial_clock") (literal 1) (some false))] else #[])
  assertions := #[.range owner.high 32] ++
    (if family.isPersistent then #[] else #[.range (scope family) 31])
  outputs := #[]
  receives := #[demandHere family,
    cursorHere family (word "final_seen") (Word256.ofPrefix "final_key")]
  sends := #[cursorHere family (literal 0) Word256.zero] }

private def key (row : Nat) : Word256 := Word256.ofPrefix s!"key_{row}"
private def finalTime (row : Nat) : Expr := word s!"final_time_{row}"
private def initialValue (family : Family) (row : Nat) : Word256 :=
  match family with
  | .transient => Word256.zero
  | .warmth => ⟨word s!"initial_warm_{row}",literal 0,literal 0,literal 0⟩
  | .persistent .factBacked => Word256.ofPrefix s!"initial_value_{row}"
  | .persistent .freshZero => Word256.zero
  | .original => Word256.ofPrefix s!"snapshot_value_{row}"

private def finalValue (family : Family) (row : Nat) : Word256 :=
  match family with
  | .original => initialValue family row
  | .warmth => ⟨word s!"final_warm_{row}",literal 0,literal 0,literal 0⟩
  | .persistent _ | .transient => Word256.ofPrefix s!"final_value_{row}"

def batch (family : Family) (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "KV declaration batches have one or sixteen rows"
  let mut inputs := contextInputs family false
  let mut instructions := #[]
  let mut assertions := #[]
  let mut receives := #[cursorHere family (word "seen") (Word256.ofPrefix "previous_key")]
  let mut sends := #[cursorHere family (literal 1) (key (count - 1))]
  for row in [:count] do
    inputs := inputs ++ limbInputs s!"key_{row}" s!"Full declaration key at row {row}" ++
      #[named s!"final_time_{row}" "Actual final history timestamp"]
    match family with
    | .persistent .factBacked =>
      inputs := inputs ++ limbInputs s!"initial_value_{row}" "Exact admitted initial persistent value" ++
        limbInputs s!"final_value_{row}" "Exact admitted final persistent value"
    | .persistent .freshZero =>
      inputs := inputs ++ limbInputs s!"final_value_{row}" "Actual private final persistent value of the fresh epoch"
    | .transient =>
      inputs := inputs ++ limbInputs s!"final_value_{row}" "Actual final transient value"
    | .warmth =>
      inputs := inputs ++ #[named s!"initial_warm_{row}" "Exact admitted initial access-set membership",
        named s!"final_warm_{row}" "Actual final canonical warmth bit"]
    | .original =>
      inputs := inputs ++ (limbInputs s!"snapshot_value_{row}"
        "Value read from the actual transaction-start persistent history") ++
        #[named s!"persistent_time_{row}" "Persistent history timestamp before the transaction-start snapshot"]
    let previous := if row = 0 then Word256.ofPrefix "previous_key" else key (row - 1)
    instructions := instructions ++ #[
      instruction s!"key_ordered_{row}" "Full unsigned 256-bit key comparison"
        (.lessThan previous.toArray (key row).toArray),
      instruction s!"final_after_initial_{row}" "Final history timestamp is not before initialization"
        (.sub64 (finalTime row) (word "initial_clock") (some false)),
      instruction s!"final_before_limit_{row}" "Final history timestamp is at most the admitted final clock"
        (.sub64 (word "final_clock") (finalTime row) (some false))]
    assertions := assertions.push (if row = 0 then
      .fieldMul (word "seen") ((word s!"key_ordered_{row}").xor (literal 1)) (literal 0)
      else .equal (word s!"key_ordered_{row}") (literal 1))
    let initial := initialValue family row
    let final := finalValue family row
    receives := receives.push (record family.kind (scope family) (key row) (finalTime row) final)
    sends := sends.push (record family.kind (scope family) (key row) (word "initial_clock") initial)
    match family with
    | .persistent .factBacked =>
      receives := receives.push (persistentFact (word "run") owner
        (scope family) (key row) initial final)
    | .persistent .freshZero => pure ()
    | .transient => pure ()
    | .warmth =>
      receives := receives.push (warmthFact (word "run") owner (scope family) (key row)
        (word s!"initial_warm_{row}"))
      assertions := assertions ++ #[.range (word s!"initial_warm_{row}") 1,
        .range (word s!"final_warm_{row}") 1]
    | .original =>
      instructions := instructions.push (instruction s!"persistent_before_snapshot_{row}"
        "Actual persistent history strictly precedes the authorized transaction-start clock"
        (.sub64 (word s!"persistent_time_{row}") (word "initial_clock") (some true)))
      receives := receives.push (record 11 (word "transaction_start_epoch") (key row)
        (word s!"persistent_time_{row}") initial)
      sends := sends.push (record 11 (word "transaction_start_epoch") (key row) (word "initial_clock") initial)
  return {
    name := s!"declare_{family.name}_{count}"
    inputs, instructions, assertions
    outputs := #[], receives, sends }

def components : Except String (Array Source) := do
  let mut result := #[]
  for family in #[Family.persistent .factBacked, .transient, .warmth, .original,
      .persistent .freshZero] do
    result := result ++ #[anchor family, ← batch family 1, ← batch family 16]
  return result

end ZkEvm.WordDsl.KvDeclarations
