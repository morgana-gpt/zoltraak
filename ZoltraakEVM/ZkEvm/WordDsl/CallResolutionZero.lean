import ZkEvm.WordDsl.CallInputs

/-! Direct zero-value CALL target lookup for nonempty, nondelegated code.
The ordinary high-address conformation excludes native targets using the
exact OR of the upper address limbs. The rare low-address conformation
checks the selected registry exactly: native addresses are 1 through 17
and 256. Warm and cold variants have distinct
owned warmth payloads; cold lookup appends one actual kind-14 journal entry
before child entry takes its rollback mark. Account/code admission remains
the authority for the complete metadata/code-object binding.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallResolutionZero
open StackStep

private def accountMetadata : Word256 :=
  ⟨word "account_nonce",word "account_code_owner",
    word "account_code_size_exists",word "account_persistent_epoch"⟩

private def oldReturn : Word256 :=
  ⟨word "old_return_owner",word "old_return_offset",word "old_return_length",literal 0⟩

private def build (cold upperAddressIsZero : Bool) : Source := Id.run do
  let target : JournalProtocol.Owner160 := if upperAddressIsZero then
      ⟨word "target_low",literal 0,literal 0⟩ else CallInputs.target
  let prepared : CallProtocol.Prepared := { CallInputs.zeroValuePacket with target }
  let metadata := AccountProtocol.decodeMetadata "account" accountMetadata
  let price := if cold then 2600 else 100
  let nextPacket : CallProtocol.Resolved := {
    prepared := { prepared with clock := word "clock_next",parentHot := word "hot_next" }
    executedCodeOwner := metadata.codeOwner,executedCodeSize := metadata.codeSize,
    isNative := literal 0,emptyTouch := literal 0,recipientMetadata := accountMetadata }
  let upperAddress := ((word "target_middle").xor (word "target_high")).xor (word "address_overlap")
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) price))).xor (word "hot_next")
  let packetInputs := if upperAddressIsZero then
      CallInputs.zeroValueInputs.filter (fun input => input.name != "target_middle" && input.name != "target_high")
    else CallInputs.zeroValueInputs
  let mut inputs := packetInputs ++ #[
    named "account_nonce" "Actual target account nonce",
    named "account_code_owner" "Actual target immutable-code owner, before code delegation",
    named "account_code_size_exists" "Actual target code size in low 32 bits and existence at bit 32",
    named "account_persistent_epoch" "Actual target persistent storage epoch",
    named "metadata_time" "Previous account-metadata timestamp in block scope zero",
    named "warm_time" "Previous account-warmth timestamp in this transaction scope",
    named "property_time" "Previous timestamp of the actual zero delegation property",
    named "old_return_owner" "Parent's prior immutable returned-RAM owner",
    named "old_return_offset" "Parent's prior returned-RAM byte offset",
    named "old_return_length" "Parent's prior returned-RAM byte length",
    named "old_return_size" "Parent's prior canonical return-size field",
    named "return_descriptor_time" "Previous parent return-descriptor timestamp",
    named "return_size_time" "Previous parent return-size timestamp"]
  let nonNativeInstructions := if upperAddressIsZero then #[
    instruction "address_below_eighteen" "Canonical flag for the exact unsigned low address below 18"
      (.lessThan #[word "target_low"] #[literal 18]),
    instruction "address_is_zero" "Canonical flag that the complete low address is zero"
      (.isZero64 (word "target_low")),
    instruction "address_is_native_256" "Canonical flag for the separate selected native address 256"
      (.isZero64 ((word "target_low").xor (literal 256)))] else #[
    instruction "address_overlap" "Conjunction for the exact OR of upper target-address limbs"
      (.and64 (word "target_middle") (word "target_high")),
    instruction "address_non_native" "Nonzero upper address excludes every declared native target"
      (.sub64 upperAddress (literal 1) (some false))]
  let mut instructions := StorageContext.decodeInstructions ++ metadata.instructions ++ nonNativeInstructions ++ #[
    instruction "code_nonempty" "This lookup selects nonempty target code"
      (.sub64 metadata.codeSize (literal 1) (some false)),
    instruction "code_owner_positive" "Owner zero is reserved for empty code"
      (.sub64 metadata.codeOwner (literal 1) (some false)),
    instruction "hot_next" "Immediate account access charge in packed parent hot"
      (.sub64 (word "parent_hot") (literal price) (some false)),
    instruction "clock_next" "Child-entry phase follows the actual lookup timestamp"
      (.add64 (word "clock") (literal 1) (some false))]
  for (field,role) in #[
      ("metadata_time","Account metadata"),("warm_time","Account warmth"),
      ("property_time","Code delegation property"),("return_descriptor_time","Parent return descriptor"),
      ("return_size_time","Parent return size")] do
    instructions := instructions.push (instruction s!"{field}_order" s!"{role} history strictly advances"
      (.sub64 (word field) (word "clock") (some true)))
  let mut receives := #[
    prepared.message,
    AccountProtocol.field target 2 (word "metadata_time") accountMetadata,
    AccountProtocol.warmth target StorageContext.transactionScope (word "warm_time") (literal (if cold then 0 else 1)),
    memory 7 metadata.codeOwner (literal 0) (word "property_time") Word256.zero,
    memory 4 (word "parent_frame") (literal 0x101) (word "return_descriptor_time") oldReturn,
    memory 4 (word "parent_frame") (literal 0x3d) (word "return_size_time")
      ⟨word "old_return_size",literal 0,literal 0,literal 0⟩]
  let mut sends := #[
    nextPacket.message,
    AccountProtocol.field target 2 (word "clock") accountMetadata,
    AccountProtocol.warmth target StorageContext.transactionScope (word "clock") (literal 1),
    memory 7 metadata.codeOwner (literal 0) (word "clock") Word256.zero,
    memory 4 (word "parent_frame") (literal 0x101) (word "clock") Word256.zero,
    memory 4 (word "parent_frame") (literal 0x3d) (word "clock") Word256.zero]
  if cold then
    inputs := inputs ++ #[named "journal_frontier" "Owned undo-head frontier before cold lookup",
      named "trail_top" "Owned undo head before the account-warmth append",
      named "journal_time" "Actual common prior timestamp of all three zero journal cells"]
    instructions := instructions ++ #[
      instruction "journal_frontier_bound" "Cold lookup occurs no earlier than the owned frontier"
        (.sub64 (word "clock") (word "journal_frontier") (some false)),
      instruction "trail_next" "One cold-account warmth append; overflow forbidden"
        (.add64 (word "trail_top") (literal 1) (some false)),
      instruction "journal_time_order" "The common zero journal-cell timestamp is strictly earlier"
        (.sub64 (word "journal_time") (word "clock") (some true))]
    receives := receives.push (JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
        Word256.zero Word256.zero Word256.zero
    sends := sends.push (JournalProtocol.head (word "run") (word "clock_next") (word "trail_next")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
        (JournalProtocol.header target (literal 14) StorageContext.transactionScope)
        Word256.zero Word256.zero
  return {
    name := s!"call_resolve_zero_value_{if cold then "cold" else "warm"}_code_{if upperAddressIsZero then "low" else "high"}_address"
    inputs,instructions
    assertions := metadata.assertions ++ (if upperAddressIsZero then #[
      .equal (word "address_below_eighteen") (word "address_is_zero"),
      .equal (word "address_is_native_256") (literal 0)] else #[.range (word "target_high") 32]) ++ #[
      .equal metadata.existsFlag (literal 1),
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[],receives,sends }

def source (cold : Bool) : Source := build cold false

/-- With upper address limbs literally zero, nonmembership in the selected
registry is (low < 18) = (low = 0), together with low != 256. -/
def lowAddressSource (cold : Bool) : Source := build cold true

def components : Array Source := #[source false,source true,lowAddressSource false,lowAddressSource true]

end ZkEvm.WordDsl.CallResolutionZero
