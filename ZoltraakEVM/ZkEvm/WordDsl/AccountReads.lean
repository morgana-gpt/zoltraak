import ZkEvm.WordDsl.AccountProtocol
import ZkEvm.WordDsl.StorageJournal
import ZkEvm.WordDsl.SourceFault
import ZkEvm.WordDsl.OpcodeDefined

/-! Direct account reads with inline authenticated histories. Account values
use block scope zero; warmth uses the current transaction scope decoded from
the actual frame context. Only cold successful access appends a warmth undo
record. Source and access-gas failures neither warm the account nor append.
Completed-next-fault bodies share warm/cold behavior through the actual
warmth bit; all inactive journal tuple fields are zero on the warm branch.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.AccountReads
open StackStep
open JournalProtocol (Owner160)

inductive ReadKind where
  | balance | codeSize | codeHash | selfBalance
  deriving DecidableEq

private def ReadKind.opcode : ReadKind → Nat
  | .balance => 0x31 | .codeSize => 0x3b | .codeHash => 0x3f | .selfBalance => 0x47

private def ReadKind.label : ReadKind → String
  | .balance => "BALANCE_0x31" | .codeSize => "EXTCODESIZE_0x3B"
  | .codeHash => "EXTCODEHASH_0x3F" | .selfBalance => "SELFBALANCE_0x47"

private def target : Owner160 :=
  ⟨word "stack_top_0", word "stack_top_1", word "target_high"⟩

private def metadataPayload : Word256 :=
  ⟨word "account_nonce", word "account_code_owner",
    word "account_code_size_exists", word "account_persistent_epoch"⟩

private def metadataInputs : Array NamedWord := #[
  named "account_nonce" "Actual account nonce in metadata key 2",
  named "account_code_owner" "Actual immutable-code owner in metadata key 2",
  named "account_code_size_exists" "Code length in low 32 bits, existence at bit 32",
  named "account_persistent_epoch" "Actual persistent epoch in metadata key 2",
  named "account_metadata_time" "Previous timestamp of the complete metadata record"]

private def earlier (name role : String) : Instruction :=
  instruction s!"{name}_difference" s!"{role} timestamp is strictly earlier than this opcode"
    (.sub64 (word name) (word "clock") (some true))

/-- Full-word exact OR, so equal nonzero limbs cannot cancel as in an XOR. -/
private def emptyAccount (balance : Word256) (nonce codeSize : Expr) : Array Instruction := Id.run do
  let values := balance.toArray ++ #[nonce, codeSize]
  let mut instructions := #[]
  let mut combined := balance.limb0
  for index in [1:values.size] do
    let next := (values[index]?).getD (literal 0)
    let name := s!"account_nonempty_overlap_{index}"
    instructions := instructions.push (instruction name "Conjunction for the exact account-emptiness OR"
      (.and64 combined next))
    combined := (combined.xor next).xor (word name)
  return instructions.push (instruction "account_is_empty"
    "Account has zero balance, nonce and code length" (.isZero64 combined))

private structure MaskedWarmthAppend where
  inputs : Array NamedWord
  instructions : Array Instruction
  receives : Array (Array Expr)
  sends : Array (Array Expr)

/-- Both sides are actual mandatory tuples. When warm, every field is
zero and the equal receive/send tuples cancel; no head or row is required.
When cold, the exact owned head and zero triple are consumed and updated.
The canonical warmth bit is constrained by the caller and its H14 read. -/
private def maskedWarmthAppend : MaskedWarmthAppend := Id.run do
  let cold := (literal 1).xor (word "account_warm")
  let active := fun suffix => word s!"active_journal_{suffix}"
  let logicalFields := #[
    ("run", word "run"), ("frontier", word "journal_frontier"),
    ("top", word "journal_top"), ("clock", word "clock"),
    ("prior_time", word "journal_time")]
  let header := JournalProtocol.header target (literal 14) StorageContext.transactionScope
  let instructions := logicalFields.map (fun (suffix,value) =>
      instruction s!"active_journal_{suffix}" s!"Journal {suffix} on the cold branch; zero when warm"
        (.fieldMul cold value)) ++
    header.toArray.mapIdx (fun index value =>
      instruction s!"active_journal_header_{index}" "Actual warmth-undo header limb when cold; zero when warm"
        (.fieldMul cold value)) ++ #[
    instruction "active_journal_frontier_difference" "Cold frontier is no later than this opcode; warm compares zero to zero"
      (.sub64 (active "clock") (active "frontier") (some false)),
    instruction "active_journal_prior_successor" "Prior triple timestamp plus one only when cold; zero when warm"
      (.add64 (active "prior_time") cold (some false)),
    instruction "active_journal_time_difference" "Cold prior time is strictly earlier; warm requires zero at most zero"
      (.sub64 (active "clock") (active "prior_successor") (some false)),
    instruction "active_journal_top_next" "Advance the actual cold top without overflow; warm remains zero"
      (.add64 (active "top") cold (some false))]
  let headBefore := #[cold.scale 21, active "run", active "frontier", active "top"]
  let headAfter := #[cold.scale 21, active "run", active "clock", active "top_next"]
  let triple := fun (journalSpace : Nat) (timestamp : Expr) (payload : Word256) =>
    #[cold, cold.scale journalSpace, active "run", active "top", timestamp] ++ payload.toArray
  return {
    inputs := #[
      named "journal_top" "Actual head top when cold; masked unused advice when warm",
      named "journal_frontier" "Actual head timestamp when cold; masked unused advice when warm",
      named "journal_time" "Common actual zero-triple timestamp when cold; masked unused advice when warm"]
    instructions
    receives := #[headBefore,
      triple 8 (active "prior_time") Word256.zero,
      triple 9 (active "prior_time") Word256.zero,
      triple 10 (active "prior_time") Word256.zero]
    sends := #[headAfter,
      triple 8 (active "clock") (Word256.ofPrefix "active_journal_header"),
      triple 9 (active "clock") Word256.zero,
      triple 10 (active "clock") Word256.zero] }

/-- Successful BALANCE/EXTCODESIZE/EXTCODEHASH warm/cold, or SELFBALANCE.
The full stack address is authenticated before its low 160-bit view is used.
-/
private def buildRead (kind : ReadKind) (cold completedNextFault : Bool) : Source := Id.run do
  let self := kind == .selfBalance
  let readsBalance := kind == .balance || self || kind == .codeHash
  let readsMetadata := kind == .codeSize || kind == .codeHash
  let owner := if self then StorageContext.owner else target
  let balance := Word256.ofPrefix "account_balance"
  let metadata := AccountProtocol.decodeMetadata "account" metadataPayload
  let hash := Word256.ofPrefix "account_code_hash"
  let price := if self then 5 else if cold then 2600 else 100
  let actualPrice := if completedNextFault && !self then
      (literal 2600).xor ((word "account_warm").scale (Nat.xor 2600 100))
    else literal price
  let mut inputs := StorageContext.inputs
  let mut instructions := if self then #[
    instruction "storage_owner_high" "Current storage-owner address bits 128 through 159"
      (.slice (word "storage_owner_scope_flags") 0 32)] ++ StorageContext.historyInstructions
    else StorageContext.instructions ++ #[instruction "target_high"
      "Low 32 bits of the third address limb; upper 96 operand bits are ignored"
      (.slice (word "stack_top_2") 0 32)]
  let mut assertions := #[]
  let mut receives := #[StorageContext.history (word "storage_context_time")]
  let mut sends := #[StorageContext.history (word "clock")]
  if readsBalance then
    inputs := inputs ++ limbInputs "account_balance" "Actual full account balance" ++ #[
      named "account_balance_time" "Previous timestamp of account balance key 0"]
    instructions := instructions.push (earlier "account_balance_time" "Account balance")
    receives := receives.push (AccountProtocol.balance owner (word "account_balance_time") balance)
    sends := sends.push (AccountProtocol.balance owner (word "clock") balance)
  if readsMetadata then
    inputs := inputs ++ metadataInputs
    instructions := instructions ++ metadata.instructions ++ #[earlier "account_metadata_time" "Account metadata"]
    assertions := assertions ++ metadata.assertions
    receives := receives.push (AccountProtocol.field owner 2 (word "account_metadata_time") metadataPayload)
    sends := sends.push (AccountProtocol.field owner 2 (word "clock") metadataPayload)
  if kind == .codeHash then
    inputs := inputs ++ limbInputs "account_code_hash" "Actual full account code hash" ++ #[
      named "account_code_hash_time" "Previous timestamp of account code-hash key 1"]
    instructions := instructions ++ #[earlier "account_code_hash_time" "Account code hash"] ++
      emptyAccount balance metadata.nonce metadata.codeSize
    for index in [:4] do
      instructions := instructions.push (instruction s!"hash_result_{index}"
        "Empty accounts return zero; nonempty accounts return the actual hash limb"
        (.fieldMul ((hash.toArray[index]?).getD (literal 0))
          ((literal 1).xor (word "account_is_empty"))))
    receives := receives.push (AccountProtocol.codeHash owner (word "account_code_hash_time") hash)
    sends := sends.push (AccountProtocol.codeHash owner (word "clock") hash)
  if !self then
    inputs := inputs.push (named "account_warm_time" "Previous timestamp of transaction-local account warmth")
    if completedNextFault then
      inputs := inputs.push (named "account_warm" "Actual canonical warmth bit; selects the cold journal obligations")
      assertions := assertions.push (.range (word "account_warm") 1)
    instructions := instructions.push (earlier "account_warm_time" "Account warmth")
    receives := receives.push (AccountProtocol.warmth owner StorageContext.transactionScope
      (word "account_warm_time") (if completedNextFault then word "account_warm" else literal (if cold then 0 else 1)))
    sends := sends.push (AccountProtocol.warmth owner StorageContext.transactionScope (word "clock") (literal 1))
    if completedNextFault then
      let journal := maskedWarmthAppend
      inputs := inputs ++ journal.inputs
      instructions := instructions ++ journal.instructions
      receives := receives ++ journal.receives
      sends := sends ++ journal.sends
    else if cold then
      inputs := inputs ++ StorageJournal.inputs
      instructions := instructions ++ StorageJournal.instructions
      receives := receives ++ StorageJournal.receives
      sends := sends.push (JournalProtocol.head (word "run") (word "clock") (word "journal_top_next")) ++
        JournalProtocol.triple (word "run") (word "journal_top") (word "clock")
          (JournalProtocol.header owner (literal 14) StorageContext.transactionScope)
          Word256.zero Word256.zero
  let result := match kind with
    | .balance | .selfBalance => balance
    | .codeSize => ⟨metadata.codeSize, literal 0, literal 0, literal 0⟩
    | .codeHash => ⟨word "hash_result_0", word "hash_result_1", word "hash_result_2", word "hash_result_3"⟩
  let next := OpcodeDefined.fragment "next_opcode" (word "fetched")
  let body : Body := {
    extraInputs := inputs
    instructions := instructions
    afterBookkeeping := if completedNextFault then next.instructions else #[]
    assertions := assertions ++ (if completedNextFault then
      next.assertions.push (.equal next.isDefined (literal 0)) else #[])
    result := result
    extraReceives := receives
    extraSends := sends }
  let suffix := if completedNextFault then "completed_next_fault"
    else if self then "variant_1" else if cold then "cold" else "warm"
  let name := s!"opcode_{kind.label}_{suffix}"
  return if self then
      if completedNextFault then pushCompletedNextFault name (literal kind.opcode) price body
      else push name (literal kind.opcode) price body
    else if completedNextFault then unaryCompletedNextFault name (literal kind.opcode) actualPrice body
    else unary name (literal kind.opcode) actualPrice body

def successful (kind : ReadKind) (cold : Bool := false) : Source :=
  buildRead kind cold false

/-- One rare body per opcode, without warm/cold or invalid-byte identifiers.
The actual read/charge/stack update precedes the checked undefined fetch. -/
def completedNextFault (kind : ReadKind) : Source :=
  buildRead kind false true

/-- A valid address-reading stack can still have insufficient access gas.
Only stack, context and warmth histories are read; their values are unchanged.
No metadata/hash/balance lookup, successor fetch or journal append is needed.
-/
def accessGasFault : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "account_opcode" opcode #[0x31,0x3b,0x3f]
  let warm := word "account_warm"
  let price := (literal 2600).xor (warm.scale (Nat.xor 2600 100))
  return {
    name := "opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_access_gas_fault"
    inputs := executionInputs ++ limbInputs "stack_top" "Actual complete address operand" ++
      StorageContext.inputs ++ #[named "source_opcode" "Actual checked account-read opcode byte",
        named "top_time" "Previous timestamp of the top stack cell",
        named "account_warm_time" "Previous timestamp of target account warmth",
        named "account_warm" "Actual canonical target-account warmth bit"]
    instructions := lookup.instructions ++ StorageContext.instructions ++ #[
      instruction "target_high" "Address bits 128 through 159; upper operand bits are ignored"
        (.slice (word "stack_top_2") 0 32),
      instruction "remaining_gas" "Actual incoming remaining gas" (.slice (word "hot") 0 32),
      instruction "stack_height" "Actual incoming stack height" (.slice (word "hot") 32 11),
      instruction "stack_index" "Address cell exists; stack underflow is forbidden"
        (.sub64 (word "stack_height") (literal 1) (some false)),
      instruction "access_gas_failed" "Actual access price exceeds the available gas"
        (.sub64 (word "remaining_gas") price (some true)),
      instruction "clock_next" "Timestamp following the failed opcode; overflow forbidden"
        (.add64 (word "clock") (literal 1) (some false)),
      earlier "top_time" "Address operand", earlier "account_warm_time" "Account warmth"]
    assertions := lookup.assertions ++ #[.range warm 1, .range (word "stack_index") 10]
    outputs := #[]
    receives := #[control opcode (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "stack_index") (word "top_time") (Word256.ofPrefix "stack_top"),
      StorageContext.history (word "storage_context_time"),
      AccountProtocol.warmth target StorageContext.transactionScope (word "account_warm_time") warm]
    sends := #[control (literal 65536) (word "clock_next") (word "pc")
      ((word "hot").xor (word "remaining_gas")),
      memory 3 (word "frame") (word "stack_index") (word "clock") (Word256.ofPrefix "stack_top"),
      StorageContext.history (word "clock"),
      AccountProtocol.warmth target StorageContext.transactionScope (word "clock") warm] }

def components : Except String (Array Source) := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "account_fault_opcode" opcode #[0x31,0x3b,0x3f]
  let ordinaryFault := SourceFault.build
    "opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_source_fault"
    opcode (literal 100) (literal 1) (literal 1024) lookup.instructions lookup.assertions
  let selfFault := SourceFault.build "opcode_SELFBALANCE_0x47_source_fault"
    opcode (literal 5) (literal 0) (literal 1023) #[] #[.equal opcode (literal 0x47)]
  return #[successful .balance, successful .balance true,
    successful .codeSize, successful .codeSize true,
    successful .codeHash, successful .codeHash true, successful .selfBalance,
    ordinaryFault, selfFault, ← accessGasFault,
    completedNextFault .balance, completedNextFault .codeSize,
    completedNextFault .codeHash, completedNextFault .selfBalance]

end ZkEvm.WordDsl.AccountReads
