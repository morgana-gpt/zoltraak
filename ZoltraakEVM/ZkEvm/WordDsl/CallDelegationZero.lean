import ZkEvm.WordDsl.CallInputs

/-! One-hop code delegation for ordinary original and destination addresses.
The first phase authenticates a genuine size-23 designation property and
the second reads only destination account metadata. Both account-access
charges precede EIP-150 forwarding in entry; their cold warmth appends
precede its rollback mark. The original recipient metadata is preserved.
No destination delegation property is inspected, so chains are not followed.
Native destinations and insufficient delegated-access gas are separate,
explicitly excluded domains; account/code/root authentication is external.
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

def components : Array Source := #[indicator false,indicator true,destination false,destination true]

end ZkEvm.WordDsl.CallDelegationZero
