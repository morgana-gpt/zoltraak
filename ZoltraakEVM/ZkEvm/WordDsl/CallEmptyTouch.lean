import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.OpcodeSet

/-! Existing-empty-account touch for ordinary zero-transfer CALL/STATICCALL.
The original target's actual balance/nonce/code length are literal zero and
its existence is literal one in authenticated histories. Resolved.emptyTouch
is literal one, separating these packets from all checked no-touch users.
Depth failure has no lifecycle/head interaction. Successful completion marks
transaction-local lifecycle key two, appending exactly one coupled undo only
when its actual prior marker is zero. Every declared native address is
excluded, so sticky RIPEMD touch belongs to a separate domain.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallEmptyTouch
open StackStep

private def metadata : Word256 :=
  AccountProtocol.metadataPayload (literal 0) (word "account_code_owner")
    (literal 0) (literal 1) (word "account_persistent_epoch")

private def resolved (prepared : CallProtocol.Prepared) : CallProtocol.Resolved := {
  prepared
  executedCodeOwner := word "account_code_owner"
  executedCodeSize := literal 0
  isNative := literal 0
  emptyTouch := literal 1
  recipientMetadata := metadata }

private def metadataInputs : Array NamedWord := #[
  named "account_code_owner" "Actual original recipient code owner with complete length zero",
  named "account_persistent_epoch" "Actual original recipient persistent epoch; never a transaction scope"]

private def oldReturn : Word256 :=
  ⟨word "old_return_owner",word "old_return_offset",word "old_return_length",literal 0⟩

/-- Specialize emptiness by literal authenticated payloads, rather than
committing zero balance/nonce advice or trusting a packet touch hint. -/
def lookup (cold : Bool) : Except String Source := do
  let opcodes ← OpcodeSet.fragment "empty_touch_lookup_opcode" (word "source_opcode") #[0xf1,0xfa]
  let upperAddress := ((word "target_middle").xor (word "target_high")).xor (word "address_overlap")
  let lowNative := ((word "address_below_eighteen").xor (word "address_is_zero")).xor
    (word "address_is_native_256")
  let price := if cold then 2600 else 100
  let gasCarries := ((word "parent_hot").xor (literal (Nat.xor (2 ^ 64 - 1) price))).xor
    (word "hot_next")
  let nextPacket := resolved { CallInputs.zeroValuePacket with
    clock := word "clock_next",parentHot := word "hot_next" }
  let mut inputs := CallInputs.zeroValueInputs ++ metadataInputs ++ #[
    named "metadata_time" "Previous actual empty-account metadata timestamp in block scope zero",
    named "balance_time" "Previous actual zero-balance timestamp in block scope zero",
    named "warm_time" "Previous actual warmth timestamp in the admitted transaction scope",
    named "old_return_owner" "Previous parent return-data owner",
    named "old_return_offset" "Previous parent return-data byte offset",
    named "old_return_length" "Previous parent return-data byte length",
    named "old_return_size" "Previous canonical parent return size",
    named "return_descriptor_time" "Previous actual parent return descriptor timestamp",
    named "return_size_time" "Previous actual parent return size timestamp"]
  let mut instructions := StorageContext.decodeInstructions ++ opcodes.instructions ++ #[
    instruction "address_overlap" "Conjunction for exact OR of the upper ninety-six target bits"
      (.and64 (word "target_middle") (word "target_high")),
    instruction "address_upper_is_zero" "Canonical flag that every upper target-address bit is zero"
      (.isZero64 upperAddress),
    instruction "address_below_eighteen" "Canonical flag for the low address being below eighteen"
      (.lessThan #[word "target_low"] #[literal 18]),
    instruction "address_is_zero" "Canonical low-address zero flag"
      (.isZero64 (word "target_low")),
    instruction "address_is_native_256" "Canonical flag for the separately registered native address 256"
      (.isZero64 ((word "target_low").xor (literal 256))),
    instruction "hot_next" "Immediately pay actual account access; preserve height and extent"
      (.sub64 (word "parent_hot") (literal price) (some false)),
    instruction "clock_next" "Touch decision follows the actual original-recipient lookup"
      (.add64 (word "clock") (literal 1) (some false))]
  for (field,role) in #[
      ("metadata_time","Original empty-account metadata"),("balance_time","Original zero balance"),
      ("warm_time","Actual account warmth"),("return_descriptor_time","Parent return descriptor"),
      ("return_size_time","Parent return size")] do
    instructions := instructions.push (instruction s!"{field}_order" s!"{role} history strictly advances"
      (.sub64 (word field) (word "clock") (some true)))
  let mut receives := #[
    CallInputs.zeroValuePacket.message,
    AccountProtocol.field CallInputs.target 2 (word "metadata_time") metadata,
    AccountProtocol.balance CallInputs.target (word "balance_time") Word256.zero,
    AccountProtocol.warmth CallInputs.target StorageContext.transactionScope
      (word "warm_time") (literal (if cold then 0 else 1)),
    memory 4 (word "parent_frame") (literal 0x101) (word "return_descriptor_time") oldReturn,
    memory 4 (word "parent_frame") (literal 0x3d) (word "return_size_time")
      ⟨word "old_return_size",literal 0,literal 0,literal 0⟩]
  let mut sends := #[
    nextPacket.message,
    AccountProtocol.field CallInputs.target 2 (word "clock") metadata,
    AccountProtocol.balance CallInputs.target (word "clock") Word256.zero,
    AccountProtocol.warmth CallInputs.target StorageContext.transactionScope (word "clock") (literal 1),
    memory 4 (word "parent_frame") (literal 0x101) (word "clock") Word256.zero,
    memory 4 (word "parent_frame") (literal 0x3d) (word "clock") Word256.zero]
  if cold then
    inputs := inputs ++ #[
      named "journal_frontier" "Actual owned head frontier before the cold warmth append",
      named "trail_top" "Actual owned head before the cold warmth append",
      named "journal_time" "Common actual prior timestamp of the three literal-zero journal cells"]
    instructions := instructions ++ #[
      instruction "journal_frontier_bound" "Cold warmth append is no earlier than the actual owned frontier"
        (.sub64 (word "clock") (word "journal_frontier") (some false)),
      instruction "trail_next" "One actual warmth undo append; overflow forbidden"
        (.add64 (word "trail_top") (literal 1) (some false)),
      instruction "journal_time_order" "The actual coupled journal-triple timestamp is strictly earlier"
        (.sub64 (word "journal_time") (word "clock") (some true))]
    receives := receives.push (JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
        Word256.zero Word256.zero Word256.zero
    sends := sends.push (JournalProtocol.head (word "run") (word "clock_next") (word "trail_next")) ++
      JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
        (JournalProtocol.header CallInputs.target (literal 14) StorageContext.transactionScope)
        Word256.zero Word256.zero
  return {
    name := s!"helper_family_CALL_0xF1__STATICCALL_0xFA_resolve_zero_value_{if cold then "cold" else "warm"}_existing_empty_touch"
    inputs,instructions
    assertions := opcodes.assertions ++ #[.range (word "target_high") 32,
      .fieldMul (word "address_upper_is_zero") lowNative (literal 0),
      .and64 gasCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
    outputs := #[],receives,sends }

private def dispatchInstructions : Array Instruction := #[
  instruction "cached_parent_fault" "Canonical shared-fault bit of the actual cached parent dispatch"
    (.slice (word "parent_dispatch") 16 1),
  instruction "resumed_parent_hot" "Keep post-lookup gas and packed fields; clear gas only after cached fault"
    (.and64 (word "parent_hot")
      ((literal (2 ^ 64 - 1)).xor ((word "cached_parent_fault").scale (2 ^ 32 - 1)))),
  instruction "clock_next" "Resume the actual parent after the completed touch decision"
    (.add64 (word "clock") (literal 1) (some false))]

private def dispatchAssertions : Array Assertion :=
  let residue := (word "parent_dispatch").xor ((word "cached_parent_fault").scale 65536)
  #[.range residue 8,.fieldMul (word "cached_parent_fault") residue (literal 0)]

private def parentControl : Array Expr :=
  #[literal 2,word "parent_dispatch",word "run",word "clock_next",word "parent_frame",
    word "parent_code",word "parent_pc",word "resumed_parent_hot",word "parent_code_size"]

/-- Marker-zero and marker-one conformations keep append ownership explicit.
The latter never reads a duplicate zero triple or changes the journal top. -/
def complete (alreadyMarked : Bool) : Except String Source := do
  let opcodes ← OpcodeSet.fragment "empty_touch_completion_opcode" (word "source_opcode") #[0xf1,0xfa]
  let depth : Word256 := ⟨word "parent_depth",literal 0,literal 0,literal 0⟩
  let mut inputs := CallInputs.zeroValueInputs ++ metadataInputs ++ #[
    named "parent_depth" "Actual parent depth from cold field 0x104",
    named "parent_depth_time" "Previous actual parent depth timestamp",
    named "marker_time" "Previous actual transaction-local empty-touch marker timestamp",
    named "journal_frontier" "Actual owned journal frontier before lifecycle touch",
    named "trail_top" "Actual owned head before lifecycle touch"]
  let mut instructions := StorageContext.decodeInstructions ++ opcodes.instructions ++ #[
    instruction "depth_bound" "Successful empty touch requires actual parent depth below 1024"
      (.sub64 (word "parent_depth") (literal 1024) (some true)),
    instruction "depth_order" "The actual parent depth history strictly advances"
      (.sub64 (word "parent_depth_time") (word "clock") (some true)),
    instruction "marker_order" "The actual lifecycle marker history strictly advances"
      (.sub64 (word "marker_time") (word "clock") (some true)),
    instruction "journal_frontier_bound" "Lifecycle touch is no earlier than the owned journal frontier"
      (.sub64 (word "clock") (word "journal_frontier") (some false)),
    instruction "parent_height" "Actual reserved-result height from packed parent hot"
      (.slice (word "parent_hot") 32 11),
    instruction "result_index" "Actual zero result slot reserved during preparation"
      (.sub64 (word "parent_height") (literal 1) (some false)),
    instruction "result_order" "The actual reserved zero timestamp precedes completion"
      (.sub64 (word "call_ticket") (word "clock") (some true))] ++ dispatchInstructions
  let nextTop := if alreadyMarked then word "trail_top" else word "trail_next"
  let mut receives := #[
    (resolved CallInputs.zeroValuePacket).message,
    memory 4 (word "parent_frame") (literal 0x104) (word "parent_depth_time") depth,
    memory 3 (word "parent_frame") (word "result_index") (word "call_ticket") Word256.zero,
    AccountProtocol.lifecycle CallInputs.target StorageContext.transactionScope 2
      (word "marker_time") (literal (if alreadyMarked then 1 else 0)),
    JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top")]
  let mut sends := #[
    parentControl,
    memory 4 (word "parent_frame") (literal 0x104) (word "clock") depth,
    memory 3 (word "parent_frame") (word "result_index") (word "clock")
      ⟨literal 1,literal 0,literal 0,literal 0⟩,
    AccountProtocol.lifecycle CallInputs.target StorageContext.transactionScope 2 (word "clock") (literal 1),
    JournalProtocol.head (word "run") (word "clock_next") nextTop]
  if !alreadyMarked then
    inputs := inputs.push (named "journal_time" "Actual common prior timestamp of the zero undo triple")
    instructions := instructions ++ #[
      instruction "trail_next" "Append exactly one empty-touch undo; overflow forbidden"
        (.add64 (word "trail_top") (literal 1) (some false)),
      instruction "journal_time_order" "The actual coupled zero undo cells are strictly earlier"
        (.sub64 (word "journal_time") (word "clock") (some true))]
    receives := receives ++ JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
      Word256.zero Word256.zero Word256.zero
    sends := sends ++ JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
      (JournalProtocol.header CallInputs.target (literal 22) StorageContext.transactionScope)
      ⟨literal 2,literal 0,literal 0,literal 0⟩ Word256.zero
  return {
    name := s!"opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_{if alreadyMarked then "already_marked" else "first_mark"}"
    inputs,instructions
    assertions := opcodes.assertions ++ dispatchAssertions ++
      #[.range (word "target_high") 32,.range (word "result_index") 10]
    outputs := #[],receives,sends }

/-- Depth failure preserves the reserved zero and performs no head or
lifecycle read/write, even though the resolved candidate requires a touch. -/
def depthFailure : Except String Source := do
  let opcodes ← OpcodeSet.fragment "empty_touch_depth_opcode" (word "source_opcode") #[0xf1,0xfa]
  let depth : Word256 := ⟨literal 1024,literal 0,literal 0,literal 0⟩
  return {
    name := "opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_depth_limit"
    inputs := CallInputs.zeroValueInputs ++ metadataInputs ++ #[
      named "parent_depth_time" "Previous timestamp of the actual literal-1024 depth field"]
    instructions := opcodes.instructions ++ #[
      instruction "parent_depth_order" "The actual depth-limit history strictly advances"
        (.sub64 (word "parent_depth_time") (word "clock") (some true))] ++ dispatchInstructions
    assertions := opcodes.assertions ++ dispatchAssertions
    outputs := #[]
    receives := #[(resolved CallInputs.zeroValuePacket).message,
      memory 4 (word "parent_frame") (literal 0x104) (word "parent_depth_time") depth]
    sends := #[parentControl,
      memory 4 (word "parent_frame") (literal 0x104) (word "clock") depth] }

def components : Except String (Array Source) := do
  return #[← lookup false,← lookup true,← complete false,← complete true,← depthFailure]

end ZkEvm.WordDsl.CallEmptyTouch
