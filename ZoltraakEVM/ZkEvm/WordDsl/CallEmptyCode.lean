import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.OpcodeSet

/-! Successful zero-explicit-transfer lookup and direct empty-code completion.
The two lookup bodies authenticate original metadata and balance, exclude the
complete selected native registry, and prove that no empty-deletion touch is
required. They preserve the existing access, warmth, return-data and journal
ordering. Completion checks actual depth and writes the reserved zero result
to one without allocating a child or materializing unused forwarded gas.
Touched existing-empty targets, native execution and nonzero transfer remain
separate domains. Account/code authentication and root authority remain
explicit enclosing obligations.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallEmptyCode
open StackStep

private def accountMetadata : Word256 :=
  AccountProtocol.metadataPayload (word "account_nonce") (word "account_code_owner")
    (literal 0) (word "account_exists") (word "account_persistent_epoch")

private def oldReturn : Word256 :=
  ⟨word "old_return_owner",word "old_return_offset",word "old_return_length",literal 0⟩

/-- Exact word OR, with conjunction words as the only materialized intermediates. -/
private def balanceOr : Expr :=
  let lower := ((word "account_balance_0").xor (word "account_balance_1")).xor
    (word "balance_lower_overlap")
  let upper := ((word "account_balance_2").xor (word "account_balance_3")).xor
    (word "balance_upper_overlap")
  (lower.xor upper).xor (word "balance_halves_overlap")

def lookup (cold : Bool) : Except String Source := do
  let opcodes ← OpcodeSet.fragment "empty_lookup_opcode" (word "source_opcode") #[0xf1,0xf2,0xf4,0xfa]
  let touchesOpcode := (opcodes.selector 0xf1).xor (opcodes.selector 0xfa)
  let upperAddress := ((word "target_middle").xor (word "target_high")).xor (word "address_overlap")
  let lowNative := ((word "address_below_eighteen").xor (word "address_is_zero")).xor
    (word "address_is_native_256")
  let lowerBalance := ((word "account_balance_0").xor (word "account_balance_1")).xor
    (word "balance_lower_overlap")
  let upperBalance := ((word "account_balance_2").xor (word "account_balance_3")).xor
    (word "balance_upper_overlap")
  let price := if cold then 2600 else 100
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) price))).xor
    (word "hot_next")
  let nextPacket : CallProtocol.Resolved := {
    prepared := { CallInputs.zeroValuePacket with clock := word "clock_next",parentHot := word "hot_next" }
    executedCodeOwner := word "account_code_owner",executedCodeSize := literal 0,
    isNative := literal 0,emptyTouch := literal 0,recipientMetadata := accountMetadata }
  let mut inputs := CallInputs.zeroValueInputs ++ #[
    named "account_nonce" "Actual original target nonce",
    named "account_code_owner" "Actual original target code owner, whose complete code length is zero",
    named "account_exists" "Actual original target existence bit in packed metadata",
    named "account_persistent_epoch" "Actual original target persistent storage epoch",
    named "metadata_time" "Previous original account-metadata timestamp in block scope zero",
    named "balance_time" "Previous original account-balance timestamp in block scope zero",
    named "warm_time" "Previous account-warmth timestamp in this transaction scope"] ++
    limbInputs "account_balance" "Actual original target balance" ++ #[
    named "old_return_owner" "Parent's prior immutable returned-RAM owner",
    named "old_return_offset" "Parent's prior returned-RAM byte offset",
    named "old_return_length" "Parent's prior returned-RAM byte length",
    named "old_return_size" "Parent's prior canonical return-size field",
    named "return_descriptor_time" "Previous parent return-descriptor timestamp",
    named "return_size_time" "Previous parent return-size timestamp"]
  let mut instructions := StorageContext.decodeInstructions ++ opcodes.instructions ++ #[
    instruction "address_overlap" "Conjunction used by the exact OR of upper target-address limbs"
      (.and64 (word "target_middle") (word "target_high")),
    instruction "address_upper_is_zero" "The full upper 96 address bits are zero exactly"
      (.isZero64 upperAddress),
    instruction "address_below_eighteen" "Canonical flag for unsigned low address below 18"
      (.lessThan #[word "target_low"] #[literal 18]),
    instruction "address_is_zero" "Canonical flag for low address zero"
      (.isZero64 (word "target_low")),
    instruction "address_is_native_256" "Canonical flag for the separate selected native address 256"
      (.isZero64 ((word "target_low").xor (literal 256))),
    instruction "balance_lower_overlap" "Conjunction for exact OR of the lower two balance limbs"
      (.and64 (word "account_balance_0") (word "account_balance_1")),
    instruction "balance_upper_overlap" "Conjunction for exact OR of the upper two balance limbs"
      (.and64 (word "account_balance_2") (word "account_balance_3")),
    instruction "balance_halves_overlap" "Conjunction for exact OR of both balance halves"
      (.and64 lowerBalance upperBalance),
    instruction "balance_is_zero" "The complete 256-bit original balance is zero exactly"
      (.isZero64 balanceOr),
    instruction "nonce_is_zero" "Canonical zero flag for the actual original target nonce"
      (.isZero64 (word "account_nonce")),
    instruction "existing_touch_opcode" "Only existing targets of CALL/STATICCALL can require this touch"
      (.fieldMul touchesOpcode (word "account_exists")),
    instruction "existing_empty_metadata" "Actual existing nonce-zero CALL/STATICCALL candidate"
      (.fieldMul (word "existing_touch_opcode") (word "nonce_is_zero")),
    instruction "hot_next" "Pay actual account access immediately within packed parent hot"
      (.sub64 (word "parent_hot") (literal price) (some false)),
    instruction "clock_next" "Entry decision follows the actual empty-code lookup"
      (.add64 (word "clock") (literal 1) (some false))]
  for (field,role) in #[
      ("metadata_time","Original account metadata"),("balance_time","Original account balance"),
      ("warm_time","Account warmth"),("return_descriptor_time","Parent return descriptor"),
      ("return_size_time","Parent return size")] do
    instructions := instructions.push (instruction s!"{field}_order" s!"{role} history strictly advances"
      (.sub64 (word field) (word "clock") (some true)))
  let balance := Word256.ofPrefix "account_balance"
  let mut receives := #[
    CallInputs.zeroValuePacket.message,
    AccountProtocol.field CallInputs.target 2 (word "metadata_time") accountMetadata,
    AccountProtocol.balance CallInputs.target (word "balance_time") balance,
    AccountProtocol.warmth CallInputs.target StorageContext.transactionScope
      (word "warm_time") (literal (if cold then 0 else 1)),
    memory 4 (word "parent_frame") (literal 0x101) (word "return_descriptor_time") oldReturn,
    memory 4 (word "parent_frame") (literal 0x3d) (word "return_size_time")
      ⟨word "old_return_size",literal 0,literal 0,literal 0⟩]
  let mut sends := #[
    nextPacket.message,
    AccountProtocol.field CallInputs.target 2 (word "clock") accountMetadata,
    AccountProtocol.balance CallInputs.target (word "clock") balance,
    AccountProtocol.warmth CallInputs.target StorageContext.transactionScope (word "clock") (literal 1),
    memory 4 (word "parent_frame") (literal 0x101) (word "clock") Word256.zero,
    memory 4 (word "parent_frame") (literal 0x3d) (word "clock") Word256.zero]
  if cold then
    inputs := inputs ++ #[named "journal_frontier" "Owned undo-head frontier before cold empty-code lookup",
      named "trail_top" "Owned undo head before the account-warmth append",
      named "journal_time" "Actual common prior timestamp of all three zero journal cells"]
    instructions := instructions ++ #[
      instruction "journal_frontier_bound" "Cold lookup is no earlier than the owned journal frontier"
        (.sub64 (word "clock") (word "journal_frontier") (some false)),
      instruction "trail_next" "One real cold-account warmth append; overflow forbidden"
        (.add64 (word "trail_top") (literal 1) (some false)),
      instruction "journal_time_order" "The common zero journal-cell timestamp is strictly earlier"
        (.sub64 (word "journal_time") (word "clock") (some true))]
    receives := receives.push (JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
        Word256.zero Word256.zero Word256.zero
    sends := sends.push (JournalProtocol.head (word "run") (word "clock_next") (word "trail_next")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
        (JournalProtocol.header CallInputs.target (literal 14) StorageContext.transactionScope)
        Word256.zero Word256.zero
  return {
    name := s!"call_resolve_zero_value_{if cold then "cold" else "warm"}_empty_code_no_touch"
    inputs,instructions
    assertions := opcodes.assertions ++ #[
      .range (word "target_high") 32,.range (word "account_exists") 1,
      .fieldMul (word "address_upper_is_zero") lowNative (literal 0),
      .fieldMul (word "existing_empty_metadata") (word "balance_is_zero") (literal 0),
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[],receives,sends }

private def recipientMetadata : Word256 :=
  ⟨word "recipient_nonce",word "recipient_code_owner",
    word "recipient_code_size_exists",word "recipient_persistent_epoch"⟩

def complete : Except String Source := do
  let opcodes ← OpcodeSet.fragment "empty_completion_opcode" (word "source_opcode") #[0xf1,0xf2,0xf4,0xfa]
  let dispatchResidue := (word "parent_dispatch").xor ((word "cached_parent_fault").scale 65536)
  let resolved : CallProtocol.Resolved := {
    prepared := CallInputs.zeroValuePacket,
    executedCodeOwner := word "executed_code_owner",executedCodeSize := literal 0,
    isNative := literal 0,emptyTouch := literal 0,recipientMetadata }
  let depth : Word256 := ⟨word "parent_depth",literal 0,literal 0,literal 0⟩
  return {
    name := "opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_empty_code_complete_no_touch"
    inputs := CallInputs.zeroValueInputs ++ #[
      named "executed_code_owner" "Resolved ordinary code owner with complete semantic length zero",
      named "recipient_nonce" "Original recipient account nonce",
      named "recipient_code_owner" "Original recipient immutable-code owner",
      named "recipient_code_size_exists" "Original recipient complete packed code size/existence",
      named "recipient_persistent_epoch" "Original recipient full persistent storage epoch",
      named "parent_depth" "Actual parent depth from cold field 0x104",
      named "parent_depth_time" "Previous timestamp of the actual parent depth field"]
    instructions := opcodes.instructions ++ #[
      instruction "depth_bound" "Empty-code success still requires actual parent depth below 1024"
        (.sub64 (word "parent_depth") (literal 1024) (some true)),
      instruction "depth_order" "The actual depth-history read strictly advances its timestamp"
        (.sub64 (word "parent_depth_time") (word "clock") (some true)),
      instruction "parent_height" "Reserved-result height from packed parent hot"
        (.slice (word "parent_hot") 32 11),
      instruction "result_index" "Actual reserved result cell below the parent height"
        (.sub64 (word "parent_height") (literal 1) (some false)),
      instruction "result_order" "The zero result written at the CALL ticket is strictly earlier"
        (.sub64 (word "call_ticket") (word "clock") (some true)),
      instruction "cached_parent_fault" "Canonical shared-fault bit of actual cached parent dispatch"
        (.slice (word "parent_dispatch") 16 1),
      instruction "resumed_parent_hot" "Keep post-lookup gas and packed fields; clear gas only for cached fault"
        (.and64 (word "parent_hot")
          ((literal (2 ^ 64 - 1)).xor ((word "cached_parent_fault").scale (2 ^ 32 - 1)))),
      instruction "clock_next" "Parent resumes immediately after successful empty-code completion"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := opcodes.assertions ++ #[
      .range (word "result_index") 10,.range dispatchResidue 8,
      .fieldMul (word "cached_parent_fault") dispatchResidue (literal 0)]
    outputs := #[]
    receives := #[resolved.message,
      memory 4 (word "parent_frame") (literal 0x104) (word "parent_depth_time") depth,
      memory 3 (word "parent_frame") (word "result_index") (word "call_ticket") Word256.zero]
    sends := #[
      #[literal 2,word "parent_dispatch",word "run",word "clock_next",word "parent_frame",
        word "parent_code",word "parent_pc",word "resumed_parent_hot",word "parent_code_size"],
      memory 4 (word "parent_frame") (literal 0x104) (word "clock") depth,
      memory 3 (word "parent_frame") (word "result_index") (word "clock")
        ⟨literal 1,literal 0,literal 0,literal 0⟩] }

def components : Except String (Array Source) := do return #[← lookup false,← lookup true,← complete]

end ZkEvm.WordDsl.CallEmptyCode
