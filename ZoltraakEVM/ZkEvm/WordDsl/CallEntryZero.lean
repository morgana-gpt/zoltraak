import ZkEvm.WordDsl.CallProtocol
import ZkEvm.WordDsl.CallGas
import ZkEvm.WordDsl.StorageContext
import ZkEvm.WordDsl.ColdFrameDeclarations
import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.OpcodeDefined

/-! Actual nonnative, nonempty child entry for zero-value CALL, CALLCODE
and STATICCALL. A specialized DELEGATECALL entry inherits the actual parent
CALLER/CALLVALUE, storage owner/epoch and static flag; zero explicit transfer
does not require its inherited CALLVALUE to vanish. Each consumes a resolved
packet, advances the owned allocator frontier, authorizes the thirteen-key cold profile and writes it inline.
The resulting child control and saved parent cells use the packed ABI.
Account resolution and preparation are separate producers of the packet.
Block-wide freshness additionally requires one canonical nonrollback
allocator stream or explicitly disjoint admitted ranges across runs.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallEntryZero
open StackStep
open JournalProtocol (Owner160)

private def target : Owner160 :=
  ⟨word "target_low",word "target_middle",word "target_high"⟩

private def recipientMetadata : Word256 :=
  ⟨word "recipient_nonce",word "recipient_code_owner",
    word "recipient_code_size_exists",word "recipient_persistent_epoch"⟩

private def prepared (isDelegateCall : Bool) : CallProtocol.Prepared := {
  run := word "run",callTicket := word "call_ticket",clock := word "clock",
  opcode := if isDelegateCall then literal 0xf4 else word "source_opcode",parentFrame := word "parent_frame",
  parentCode := word "parent_code",parentPC := word "parent_pc",parentHot := word "parent_hot",
  parentCodeSize := word "parent_code_size",parentDispatch := word "parent_dispatch",
  storageContext := StorageContext.payload,target,
  requestedGas := word "requested_gas",explicitValue := Word256.zero,
  inputOffset := word "input_offset",inputLength := word "input_length",
  outputOffset := word "output_offset",outputLength := word "output_length",failed := literal 0 }

private def resolved (isDelegateCall : Bool) : CallProtocol.Resolved := {
  prepared := prepared isDelegateCall,executedCodeOwner := word "executed_code_owner",executedCodeSize := word "executed_code_size",
  isNative := literal 0,emptyTouch := literal 0,
  recipientMetadata }

private def inputs : Array NamedWord := #[
  named "run" "Execution identifier",
  named "call_ticket" "Original CALL timestamp identifying the resolved invocation",
  named "clock" "Actual resolved-call timestamp",
  named "source_opcode" "Checked zero-value CALL, CALLCODE or STATICCALL opcode",
  named "parent_frame" "Suspended parent's stack/RAM/cold owner",
  named "parent_code" "Suspended parent's immutable-code owner",
  named "parent_pc" "Cached parent successor PC",
  named "parent_hot" "Packed parent remaining gas (32 bits), reserved height (11 bits), paid extent (21 bits)",
  named "parent_code_size" "Parent's semantic code length",
  named "parent_dispatch" "Cached parent successor byte or shared fault 65536"] ++
  StorageContext.payloadInputs ++ #[
  named "target_low" "Target address bits zero through 63",
  named "target_middle" "Target address bits 64 through 127",
  named "target_high" "Target address bits 128 through 159",
  named "requested_gas" "Exact 33-bit requested-gas view from preparation",
  named "input_offset" "Admitted calldata byte offset in parent RAM; zero for an empty range",
  named "input_length" "Admitted calldata byte length",
  named "output_offset" "Admitted parent output-range byte offset; zero for an empty range",
  named "output_length" "Admitted parent output capacity",
  named "executed_code_owner" "Resolved nonnative immutable-code owner",
  named "executed_code_size" "Resolved positive semantic code length",
  named "recipient_nonce" "Original recipient's account nonce",
  named "recipient_code_owner" "Original recipient's immutable-code owner, before any delegation",
  named "recipient_code_size_exists" "Original recipient's code size in bits zero through 31 and existence at bit 32",
  named "recipient_persistent_epoch" "Original recipient's full storage epoch, before any delegation",
  named "child_frame" "Globally fresh positive child stack/RAM/cold owner",
  named "ram_limit" "Declared actual child RAM size in words, at most 21 bits",
  named "stack_limit" "Declared actual child stack size, at most 1024 cells",
  named "final_clock" "Upper bound for final child resource timestamps",
  named "parent_depth" "Actual parent depth from cold field 0x104",
  named "depth_time" "Previous timestamp of the parent depth field",
  named "journal_frontier" "Current owned undo-head frontier",
  named "trail_top" "Current undo head saved as the child's rollback mark"] ++
  limbInputs "first_code" "Actual first immutable-code word" ++ #[
  named "code_time" "Previous timestamp of that first code word"]

private def build (isDelegateCall : Bool) : Except String Source := do
  let lookup ← if isDelegateCall then
      pure { instructions := #[],assertions := #[],selectors := #[] }
    else OpcodeSet.fragment "entry_opcode" (word "source_opcode") #[0xf1,0xf2,0xfa]
  let sameStorage := lookup.selector 0xf2
  let staticCall := lookup.selector 0xfa
  let parentOwner := StorageContext.owner
  let childOwner : Owner160 := if isDelegateCall then parentOwner else
    ⟨target.low.xor (word "child_owner_difference_0"),
      target.middle.xor (word "child_owner_difference_1"),
      target.high.xor (word "child_owner_difference_2")⟩
  let childStatic := if isDelegateCall then StorageContext.isStatic
    else (StorageContext.isStatic.xor staticCall).xor (word "static_overlap")
  let childEpoch := if isDelegateCall then StorageContext.persistentEpoch
    else (word "recipient_persistent_epoch").xor (word "child_epoch_difference")
  let inheritedCaller : Word256 :=
    ⟨word "parent_caller_low",word "parent_caller_middle",word "parent_caller_high",literal 0⟩
  let inheritedValue := Word256.ofPrefix "parent_call_value"
  let gas := CallGas.forwarding "entry_gas" (word "available_gas") (word "requested_gas") (literal 0)
  let defined := OpcodeDefined.fragment "first_opcode" (word "fetched")
  let savedHot := ((word "parent_hot").xor (word "available_gas")).xor gas.retained
  let childDispatch := (word "checked_dispatch").xor ((defined.isDefined.xor (literal 1)).scale 65536)
  let payloads : Array Word256 := #[
    ⟨childOwner.low,childOwner.middle,childOwner.high,literal 0⟩,
    if isDelegateCall then inheritedCaller else ⟨parentOwner.low,parentOwner.middle,parentOwner.high,literal 0⟩,
    if isDelegateCall then inheritedValue else Word256.zero,
    ⟨word "input_length",literal 0,literal 0,literal 0⟩,
    Word256.zero,
    ⟨word "parent_frame",word "input_offset",word "input_length",literal 0⟩,
    Word256.zero,
    StorageContext.payloadFor childOwner childStatic StorageContext.transactionScope childEpoch,
    Word256.zero,
    ⟨word "child_depth",literal 0,literal 0,literal 0⟩,
    ⟨word "parent_frame",word "parent_code",word "parent_code_size",word "parent_pc"⟩,
    ⟨savedHot,word "parent_dispatch",literal 0,literal 0⟩,
    ⟨word "output_offset",word "output_length",word "trail_top",literal 0⟩]
  if payloads.size != ColdFrameDeclarations.profile.size then
    throw "CALL entry cold payloads do not match the fixed thirteen-key profile"
  let mut instructions := lookup.instructions ++ StorageContext.decodeInstructions
  if !isDelegateCall then
    for limb in [:3] do
      instructions := instructions.push (instruction s!"child_owner_difference_{limb}"
        "Select parent storage owner for CALLCODE and target storage owner otherwise"
        (.fieldMul sameStorage ((parentOwner.toArray[limb]?.getD (literal 0)).xor
          (target.toArray[limb]?.getD (literal 0)))))
  instructions := instructions ++ (if isDelegateCall then #[] else #[
    instruction "child_epoch_difference" "Select parent epoch for CALLCODE and original recipient epoch otherwise"
      (.fieldMul sameStorage (StorageContext.persistentEpoch.xor (word "recipient_persistent_epoch"))),
    instruction "static_overlap" "Conjunction implementing inherited static OR STATICCALL"
      (.fieldMul StorageContext.isStatic staticCall)]) ++ #[
    instruction "available_gas" "Actual remaining gas from the resolved packed parent hot word"
      (.slice (word "parent_hot") 0 32)] ++ gas.instructions ++ #[
    instruction "owner_next" "Checked global child-owner frontier successor"
      (.add64 (word "child_frame") (literal 1) (some false)),
    instruction "owner_positive" "Owner zero is reserved and cannot become a child frame"
      (.sub64 (word "child_frame") (literal 1) (some false)),
    instruction "distinct_parent" "A fresh child frame differs from the suspended parent"
      (.sub64 ((word "child_frame").xor (word "parent_frame")) (literal 1) (some false)),
    instruction "clock_next" "First child opcode timestamp"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "final_clock_bound" "Initialization fits the authorized final resource clock"
      (.sub64 (word "final_clock") (word "clock") (some false)),
    instruction "stack_limit_bound" "Declared child stack has no more than 1024 cells"
      (.sub64 (literal 1024) (word "stack_limit") (some false)),
    instruction "depth_bound" "The parent depth is strictly below 1024"
      (.sub64 (word "parent_depth") (literal 1024) (some true)),
    instruction "child_depth" "Exact successor depth for this admitted child"
      (.add64 (word "parent_depth") (literal 1) (some false)),
    instruction "depth_order" "Parent depth read strictly advances its real timestamp"
      (.sub64 (word "depth_time") (word "clock") (some true)),
    instruction "journal_bound" "Undo-head frontier is no later than this entry"
      (.sub64 (word "clock") (word "journal_frontier") (some false)),
    instruction "parent_height" "Reserved-result height in the packed parent hot word"
      (.slice (word "parent_hot") 32 11),
    instruction "result_index" "A reserved parent result cell exists"
      (.sub64 (word "parent_height") (literal 1) (some false)),
    instruction "code_nonempty" "This conformation executes nonempty code"
      (.sub64 (word "executed_code_size") (literal 1) (some false)),
    instruction "code_order" "The first code read strictly advances its real timestamp"
      (.sub64 (word "code_time") (word "clock") (some true)),
    instruction "fetched" "Actual first opcode byte, at code byte zero"
      (.codeByte (Word256.ofPrefix "first_code").toArray (literal 31))] ++ defined.instructions ++ #[
    instruction "checked_dispatch" "Keep the fetched byte only if it is a defined opcode"
      (.fieldMul defined.isDefined (word "fetched")),
    instruction "child_gas" "Undefined first opcode enters shared fault with zero gas"
      (.fieldMul defined.isDefined gas.childGas)]
  let mut receives := #[
    (resolved isDelegateCall).message,
    #[literal 27,word "child_frame"],
    memory 4 (word "parent_frame") (literal 0x104) (word "depth_time")
      ⟨word "parent_depth",literal 0,literal 0,literal 0⟩,
    JournalProtocol.head (word "run") (word "journal_frontier") (word "trail_top"),
    memory 5 (word "executed_code_owner") (literal 0) (word "code_time") (Word256.ofPrefix "first_code")]
  let mut sends := #[
    #[literal 27,word "owner_next"],
    #[literal 25,word "run",word "child_frame"],
    #[literal 2,childDispatch,word "run",word "clock_next",word "child_frame",
      word "executed_code_owner",literal 1,word "child_gas",word "executed_code_size"],
    memory 4 (word "parent_frame") (literal 0x104) (word "clock")
      ⟨word "parent_depth",literal 0,literal 0,literal 0⟩,
    JournalProtocol.head (word "run") (word "clock_next") (word "trail_top"),
    memory 5 (word "executed_code_owner") (literal 0) (word "clock") (Word256.ofPrefix "first_code"),
    #[literal 5,literal 0,word "run",word "child_frame",word "ram_limit",word "final_clock"],
    #[literal 5,literal 3,word "run",word "child_frame",word "stack_limit",word "final_clock"],
    ColdFrameDeclarations.demand (word "run") (word "child_frame") (word "final_clock")]
  let mut sourceInputs := inputs
  if isDelegateCall then
    sourceInputs := (inputs.filter (fun input => input.name != "source_opcode")) ++ #[
      named "parent_caller_low" "Actual inherited CALLER address bits zero through 63",
      named "parent_caller_middle" "Actual inherited CALLER address bits 64 through 127",
      named "parent_caller_high" "Actual inherited CALLER address bits 128 through 159"] ++
      limbInputs "parent_call_value" "Actual full inherited CALLVALUE; no new value transfer" ++ #[
        named "parent_caller_time" "Previous timestamp of the actual parent CALLER field",
        named "parent_value_time" "Previous timestamp of the actual parent CALLVALUE field"]
    instructions := instructions ++ #[
      instruction "parent_caller_order" "Actual inherited CALLER read strictly advances its timestamp"
        (.sub64 (word "parent_caller_time") (word "clock") (some true)),
      instruction "parent_value_order" "Actual inherited CALLVALUE read strictly advances its timestamp"
        (.sub64 (word "parent_value_time") (word "clock") (some true))]
    receives := receives ++ #[
      memory 4 (word "parent_frame") (literal 0x33) (word "parent_caller_time") inheritedCaller,
      memory 4 (word "parent_frame") (literal 0x34) (word "parent_value_time") inheritedValue]
    sends := sends ++ #[
      memory 4 (word "parent_frame") (literal 0x33) (word "clock") inheritedCaller,
      memory 4 (word "parent_frame") (literal 0x34) (word "clock") inheritedValue]
  for index in [:ColdFrameDeclarations.profile.size] do
    let key := ((ColdFrameDeclarations.profile[index]?).getD (0,"")).1
    receives := receives.push (memory 4 (word "child_frame") (literal key) (literal 0) Word256.zero)
    sends := sends.push (memory 4 (word "child_frame") (literal key) (word "clock")
      (payloads[index]?.getD Word256.zero))
  return {
    name := if isDelegateCall then "opcode_DELEGATECALL_0xF4_entry"
      else "opcode_family_CALL_0xF1__CALLCODE_0xF2__STATICCALL_0xFA_entry_zero_value"
    inputs := sourceInputs, instructions
    -- available_gas is already a certified 32-bit slice; public zero stipend
    -- keeps forwarded gas as a bounded affine view. CodeByte likewise
    -- certifies fetched's byte range. Their duplicate range assertions add
    -- no premise and are omitted from this bespoke source.
    assertions := lookup.assertions ++ #[
      .range (word "target_high") 32,.range (word "ram_limit") 21,
      .range (word "result_index") 10] ++
      (if isDelegateCall then #[.range (word "parent_caller_high") 32] else #[])
    outputs := #[],receives,sends }

def source : Except String Source := build false

/-- DELEGATECALL entry, separately from code-delegation resolution. -/
def delegate : Except String Source := build true

def components : Except String (Array Source) := do return #[← source,← delegate]

end ZkEvm.WordDsl.CallEntryZero
