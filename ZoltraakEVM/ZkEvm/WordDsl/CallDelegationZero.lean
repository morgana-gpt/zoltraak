import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.FrameProtocol

/-! One-hop code delegation for ordinary original and destination addresses.
The first phase authenticates a genuine size-23 designation property and
the second reads only destination account metadata. Both account-access
charges precede EIP-150 forwarding in entry; their cold warmth appends
precede its rollback mark. The original recipient metadata is preserved.
No destination delegation property is inspected, so chains are not followed.
Native destinations use one warm-only empty-code outcome under the selected
valid transaction profile. A pooled access-gas fault preserves the actual
warmth payload before exceptional halt. Account/code/root authentication
and warm-set admission remain external.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallDelegationZero
open StackStep
open JournalProtocol (Owner160)

private structure OrdinaryAddressCheck where
  instructions : Array Instruction
  assertions : Array Assertion

/-- Exclude exactly addresses 1 through 17 and 256 over the full 160 bits. -/
private def ordinaryAddress (registerPrefix : String) (address : Owner160) : OrdinaryAddressCheck :=
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let emit := fun suffix role operation => instruction s!"{registerPrefix}_{suffix}" role operation
  let upper := (address.middle.xor address.high).xor (localWord "upper_overlap")
  let nativeLow := ((localWord "below_eighteen").xor (localWord "low_is_zero")).xor
    (localWord "is_native_256")
  {
    instructions := #[
      emit "upper_overlap" "Conjunction for exact OR of the upper address limbs"
        (.and64 address.middle address.high),
      emit "upper_is_zero" "Canonical flag for all upper 96 address bits being zero"
        (.isZero64 upper),
      emit "below_eighteen" "Canonical flag for the complete low address below 18"
        (.lessThan #[address.low] #[literal 18]),
      emit "low_is_zero" "Canonical flag for low address zero"
        (.isZero64 address.low),
      emit "is_native_256" "Canonical flag for the selected native low address 256"
        (.isZero64 (address.low.xor (literal 256)))]
    assertions := #[.range address.high 32,
      .fieldMul (localWord "upper_is_zero") nativeLow (literal 0)] }

private structure ColdWarmthAppend where
  inputs : Array NamedWord := #[]
  instructions : Array Instruction := #[]
  receives : Array (Array Expr) := #[]
  sends : Array (Array Expr) := #[]

private def coldWarmthAppend (cold : Bool) (owner : Owner160) : ColdWarmthAppend :=
  if !cold then {} else {
    inputs := #[named "journal_frontier" "Owned undo-head frontier before this cold-account lookup",
      named "trail_top" "Actual undo head before this cold-account warmth append",
      named "journal_time" "Actual common prior timestamp of the three zero journal cells"]
    instructions := #[
      instruction "journal_frontier_bound" "This lookup is no earlier than the owned journal frontier"
        (.sub64 (word "clock") (word "journal_frontier") (some false)),
      instruction "trail_next" "Append exactly one cold-account warmth record without overflow"
        (.add64 (word "trail_top") (literal 1) (some false)),
      instruction "journal_time_order" "The coupled zero journal triple has a strictly earlier timestamp"
        (.sub64 (word "journal_time") (word "clock") (some true))]
    receives := #[JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top")] ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
        Word256.zero Word256.zero Word256.zero
    sends := #[JournalProtocol.head (word "run") (word "clock_next") (word "trail_next")] ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
        (JournalProtocol.header owner (literal 14) StorageContext.transactionScope)
        Word256.zero Word256.zero }

private def originalMetadata : Word256 :=
  AccountProtocol.metadataPayload (word "recipient_nonce") (word "recipient_code_owner")
    (literal 23) (literal 1) (word "recipient_persistent_epoch")

private def delegateAddress : Owner160 :=
  ⟨word "delegate_low",word "delegate_middle",word "delegate_high"⟩

private def originalMetadataInputs : Array NamedWord := #[
  named "recipient_nonce" "Actual original recipient nonce",
  named "recipient_code_owner" "Original recipient code owner with authenticated designation length 23",
  named "recipient_persistent_epoch" "Actual original recipient persistent epoch, never replaced by the code destination's epoch"]

private def delegateInputs : Array NamedWord := #[
  named "delegate_low" "Actual designation address bits zero through 63",
  named "delegate_middle" "Actual designation address bits 64 through 127",
  named "delegate_high" "Actual designation address bits 128 through 159"]

private def delegatedPacket : CallProtocol.Delegated := {
  prepared := CallInputs.zeroValuePacket,delegateAddress,recipientMetadata := originalMetadata }

/-- First lookup: original account metadata and its real designation property. -/
def indicator (cold : Bool) : Source := Id.run do
  let addressCheck := ordinaryAddress "original_target" CallInputs.target
  let append := coldWarmthAppend cold CallInputs.target
  let price := if cold then 2600 else 100
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) price))).xor
    (word "hot_next")
  let designation : Word256 :=
    ⟨delegateAddress.low,delegateAddress.middle,
      delegateAddress.high.xor (literal (2 ^ 32)),literal 0⟩
  let outgoing : CallProtocol.Delegated := {
    prepared := { CallInputs.zeroValuePacket with clock := word "clock_next",parentHot := word "hot_next" }
    delegateAddress,recipientMetadata := originalMetadata }
  let oldReturn : Word256 :=
    ⟨word "old_return_owner",word "old_return_offset",word "old_return_length",literal 0⟩
  let mut instructions := StorageContext.decodeInstructions ++ addressCheck.instructions ++ #[
    instruction "code_owner_positive" "Owner zero cannot contain the authenticated nonempty designation"
      (.sub64 (word "recipient_code_owner") (literal 1) (some false)),
    instruction "hot_next" "Pay the original target access before the delegated lookup and EIP-150 cap"
      (.sub64 (word "parent_hot") (literal price) (some false)),
    instruction "clock_next" "The delegated lookup has a distinct following timestamp"
      (.add64 (word "clock") (literal 1) (some false))]
  for (field,role) in #[
      ("metadata_time","Original account metadata"),("property_time","Original designation property"),
      ("warm_time","Original account warmth"),("return_descriptor_time","Parent return descriptor"),
      ("return_size_time","Parent return size")] do
    instructions := instructions.push (instruction s!"{field}_order" s!"{role} read strictly advances its actual timestamp"
      (.sub64 (word field) (word "clock") (some true)))
  return {
    name := s!"call_resolve_zero_value_{if cold then "cold" else "warm"}_delegation_indicator"
    inputs := CallInputs.zeroValueInputs ++ originalMetadataInputs ++ delegateInputs ++ #[
      named "metadata_time" "Previous original account-metadata timestamp",
      named "property_time" "Previous timestamp of the genuine namespace-7 designation property",
      named "warm_time" "Previous original-target warmth timestamp",
      named "old_return_owner" "Parent's previous returned-RAM owner",
      named "old_return_offset" "Parent's previous returned-RAM offset",
      named "old_return_length" "Parent's previous returned-RAM length",
      named "old_return_size" "Parent's previous canonical return-size word",
      named "return_descriptor_time" "Previous parent return-descriptor timestamp",
      named "return_size_time" "Previous parent return-size timestamp"] ++ append.inputs
    instructions := instructions ++ append.instructions
    assertions := addressCheck.assertions ++ #[.range delegateAddress.high 32,
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[]
    receives := #[CallInputs.zeroValuePacket.message,
      AccountProtocol.field CallInputs.target 2 (word "metadata_time") originalMetadata,
      memory 7 (word "recipient_code_owner") (literal 0) (word "property_time") designation,
      AccountProtocol.warmth CallInputs.target StorageContext.transactionScope
        (word "warm_time") (literal (if cold then 0 else 1)),
      memory 4 (word "parent_frame") (literal 0x101) (word "return_descriptor_time") oldReturn,
      memory 4 (word "parent_frame") (literal 0x3d) (word "return_size_time")
        ⟨word "old_return_size",literal 0,literal 0,literal 0⟩] ++ append.receives
    sends := #[outgoing.message,
      AccountProtocol.field CallInputs.target 2 (word "clock") originalMetadata,
      memory 7 (word "recipient_code_owner") (literal 0) (word "clock") designation,
      AccountProtocol.warmth CallInputs.target StorageContext.transactionScope (word "clock") (literal 1),
      memory 4 (word "parent_frame") (literal 0x101) (word "clock") Word256.zero,
      memory 4 (word "parent_frame") (literal 0x3d) (word "clock") Word256.zero] ++ append.sends }

private def selectedMetadata : Word256 :=
  ⟨word "delegate_nonce",word "delegate_code_owner",
    word "delegate_code_size_exists",word "delegate_persistent_epoch"⟩

/-- Second lookup: select raw destination code once, without following a property. -/
def destination (cold : Bool) : Source := Id.run do
  let addressCheck := ordinaryAddress "delegate_target" delegateAddress
  let append := coldWarmthAppend cold delegateAddress
  let selected := AccountProtocol.decodeMetadata "selected" selectedMetadata
  let price := if cold then 2600 else 100
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) price))).xor
    (word "hot_next")
  let outgoing : CallProtocol.Resolved := {
    prepared := { CallInputs.zeroValuePacket with clock := word "clock_next",parentHot := word "hot_next" }
    executedCodeOwner := selected.codeOwner,executedCodeSize := selected.codeSize,
    isNative := literal 0,emptyTouch := literal 0,recipientMetadata := originalMetadata }
  return {
    name := s!"call_resolve_delegated_zero_value_{if cold then "cold" else "warm"}_ordinary_destination"
    inputs := CallInputs.zeroValueInputs ++ originalMetadataInputs ++ delegateInputs ++ #[
      named "delegate_nonce" "Actual selected account nonce, independent of the original recipient",
      named "delegate_code_owner" "Actual destination raw code owner selected for execution",
      named "delegate_code_size_exists" "Complete selected raw code size/existence carrier",
      named "delegate_persistent_epoch" "Selected account epoch, authenticated but never used as the child's storage epoch",
      named "metadata_time" "Previous selected-account metadata timestamp, including the first lookup for self-delegation",
      named "warm_time" "Previous destination warmth timestamp, including the first lookup for self-delegation"] ++ append.inputs
    instructions := StorageContext.decodeInstructions ++ addressCheck.instructions ++ selected.instructions ++ #[
      instruction "hot_next" "Pay the second account access before entry's EIP-150 cap or forwarding"
        (.sub64 (word "parent_hot") (literal price) (some false)),
      instruction "clock_next" "Entry follows the completed one-hop destination lookup"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "metadata_time_order" "Selected-account metadata read strictly advances its actual timestamp"
        (.sub64 (word "metadata_time") (word "clock") (some true)),
      instruction "warm_time_order" "Destination warmth read strictly advances its actual timestamp"
        (.sub64 (word "warm_time") (word "clock") (some true))] ++ append.instructions
    assertions := addressCheck.assertions ++ selected.assertions ++ #[
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[]
    receives := #[delegatedPacket.message,
      AccountProtocol.field delegateAddress 2 (word "metadata_time") selectedMetadata,
      AccountProtocol.warmth delegateAddress StorageContext.transactionScope
        (word "warm_time") (literal (if cold then 0 else 1))] ++ append.receives
    sends := #[outgoing.message,
      AccountProtocol.field delegateAddress 2 (word "clock") selectedMetadata,
      AccountProtocol.warmth delegateAddress StorageContext.transactionScope (word "clock") (literal 1)] ++ append.sends }

/-- All precompiles start warm in the admitted transaction profile. The
full destination address is bound through literal-zero upper packet words.
No accelerator or destination account metadata is consulted: EIP-7702
requires this destination to execute empty code rather than a precompile.
-/
def nativeDestination : Source := Id.run do
  let nativeAddress : Owner160 := ⟨word "delegate_low",literal 0,literal 0⟩
  let incoming : CallProtocol.Delegated := {
    prepared := CallInputs.zeroValuePacket,delegateAddress := nativeAddress,
    recipientMetadata := originalMetadata }
  let outgoing : CallProtocol.Resolved := {
    prepared := { CallInputs.zeroValuePacket with clock := word "clock_next",parentHot := word "hot_next" }
    executedCodeOwner := literal 0,executedCodeSize := literal 0,isNative := literal 0,
    emptyTouch := literal 0,recipientMetadata := originalMetadata }
  let nativeLow := ((word "native_below_eighteen").xor (word "native_low_is_zero")).xor
    (word "native_is_256")
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) 100))).xor
    (word "hot_next")
  return {
    name := "call_resolve_delegated_zero_value_warm_native_destination_empty_code"
    inputs := CallInputs.zeroValueInputs ++ originalMetadataInputs ++ #[
      named "delegate_low" "Complete native destination address; its upper 96 bits are literal zero",
      named "warm_time" "Previous timestamp of the actual literal-warm destination history"]
    instructions := #[
      instruction "transaction_scope" "Exact transaction scope from the admitted packed parent context"
        (.slice StorageContext.payload.limb2 33 31),
      instruction "native_below_eighteen" "Canonical flag for complete destination below 18"
        (.lessThan #[word "delegate_low"] #[literal 18]),
      instruction "native_low_is_zero" "Canonical flag for destination zero, which is not native"
        (.isZero64 (word "delegate_low")),
      instruction "native_is_256" "Canonical flag for the separate selected native address 256"
        (.isZero64 ((word "delegate_low").xor (literal 256))),
      instruction "hot_next" "Pay the actual warm delegated-access charge before empty-code entry"
        (.sub64 (word "parent_hot") (literal 100) (some false)),
      instruction "warm_time_order" "The actual warm history read strictly advances its timestamp"
        (.sub64 (word "warm_time") (word "clock") (some true)),
      instruction "clock_next" "The empty-code entry decision follows native destination resolution"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := #[.equal nativeLow (literal 1),
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[]
    receives := #[incoming.message,
      AccountProtocol.warmth nativeAddress (word "transaction_scope") (word "warm_time") (literal 1)]
    sends := #[outgoing.message,
      AccountProtocol.warmth nativeAddress (word "transaction_scope") (word "clock") (literal 1)] }

/-- Exceptional access failure uses the actual canonical warmth and leaves
its payload unchanged. First-phase effects remain owned for the enclosing
frame rollback. No second metadata read, warming append or allocation is
authorized by this outcome.
-/
def accessGasFault : Source := Id.run do
  let price := (literal 100).xor
    (((word "was_warm").xor (literal 1)).scale (Nat.xor 100 2600))
  return {
    name := "call_resolve_delegated_zero_value_account_access_gas_fault"
    inputs := CallInputs.zeroValueInputs ++ originalMetadataInputs ++ delegateInputs ++ #[
      named "was_warm" "Actual canonical destination warmth in this transaction scope",
      named "warm_time" "Previous timestamp of the actual destination warmth history"]
    instructions := #[
      instruction "remaining_gas" "Actual gas remaining after the first lookup and memory charges"
        (.slice (word "parent_hot") 0 32),
      instruction "transaction_scope" "Exact transaction scope from the admitted packed parent context"
        (.slice StorageContext.payload.limb2 33 31),
      instruction "insufficient_gas" "Borrow proves gas is below the genuine warm/cold delegated-access charge"
        (.sub64 (word "remaining_gas") price (some true)),
      instruction "warm_time_order" "The actual warmth history read strictly advances its timestamp"
        (.sub64 (word "warm_time") (word "clock") (some true)),
      instruction "clock_next" "Exceptional parent halt follows the failed delegated-access charge"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := #[.range (word "was_warm") 1]
    outputs := #[]
    receives := #[delegatedPacket.message,
      AccountProtocol.warmth delegateAddress (word "transaction_scope") (word "warm_time") (word "was_warm")]
    sends := #[FrameProtocol.halt (word "run") (word "parent_frame") (word "clock_next")
      (literal 2) (literal 0) (literal 0) (literal 0) (literal 0),
      AccountProtocol.warmth delegateAddress (word "transaction_scope") (word "clock") (word "was_warm")] }

def components : Array Source :=
  #[indicator false,indicator true,destination false,destination true,nativeDestination,accessGasFault]

end ZkEvm.WordDsl.CallDelegationZero
