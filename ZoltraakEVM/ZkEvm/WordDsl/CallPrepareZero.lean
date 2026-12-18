import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.CallGas
import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.OpcodeDefined

/-! Direct successful zero-value CALL preparation. The value-argument body
shares CALL/CALLCODE and authenticates a literal-zero amount at its actual
stack port. DELEGATECALL/STATICCALL share six arguments. Zero explicit
transfer does not require DELEGATECALL's inherited CALLVALUE to be zero. Both permit arbitrary full EVM
word offsets for empty ranges, charge any memory growth immediately and
reserve the last argument cell as the zero result. Shared successor-fault
bodies retain all completed CALL effects and defer parent exceptional halt
until the actual child return. Source/quote failures are separate work.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallPrepareZero
open StackStep

private structure RangeView where
  instructions : Array Instruction
  assertions : Array Assertion
  offset : Expr
  count : Expr
  extent : Expr

/-- Successful lengths fit 26 bits. An empty length places no restriction
on the original offset; the packet's effective offset is then zero. Every
upper offset limb is checked when the length is nonzero, before rounding.
-/
private def rangeView (registerPrefix : String) : RangeView := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let emit := fun suffix role operation => instruction s!"{registerPrefix}_{suffix}" role operation
  let offset := Word256.ofPrefix s!"{registerPrefix}_offset"
  let count := localWord "length"
  let active := (localWord "empty").xor (literal 1)
  let mut assertions := #[Assertion.range count 26,
    .fieldMul active (offset.limb0.xor (localWord "offset_low")) (literal 0)]
  for limb in [1:4] do
    assertions := assertions.push (.fieldMul active
      (offset.toArray[limb]?.getD (literal 0)) (literal 0))
  return {
    instructions := #[
      emit "empty" "Canonical flag for an empty byte range" (.isZero64 count),
      emit "offset_low" "Low offset bits, admitted only when the range is nonempty"
        (.slice offset.limb0 0 26),
      emit "effective_offset" "Empty ranges use offset zero; nonempty ranges retain the complete admitted offset"
        (.fieldMul active (localWord "offset_low")),
      emit "end" "Exact admitted offset plus count, before word rounding"
        (.add64 (localWord "effective_offset") count (some false)),
      emit "rounded_end" "Full byte end plus 31, without truncation"
        (.add64 (localWord "end") (literal 31) (some false)),
      emit "extent" "Complete rounded word extent; an empty range gives zero"
        (.slice (localWord "rounded_end") 5 59)]
    assertions,offset := localWord "effective_offset",count,extent := localWord "extent" }

private def countWord (registerPrefix : String) : Word256 :=
  ⟨word s!"{registerPrefix}_length",literal 0,literal 0,literal 0⟩

/-- The growth body selects the maximum complete extent and makes one real
memory_expand call. Its helper result is not an unconstrained pricing hint.
The within body checks both extents directly and needs no helper receipt.
-/
private inductive MemoryCase where
  | within | grow | anySuccessful
  deriving DecidableEq

private def build (valueArguments : Bool) (memoryCase : MemoryCase) (nextFault : Bool) : Except String Source := do
  let hasMemoryCall := memoryCase != .within
  let argumentCount := if valueArguments then 7 else 6
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "prepare_opcode" opcode
    (if valueArguments then #[0xf1,0xf2] else #[0xf4,0xfa])
  let input := rangeView "input"
  let output := rangeView "output"
  let request := CallGas.requestView "request" (Word256.ofPrefix "requested_gas")
  let defined := OpcodeDefined.fragment "successor" (word "fetched")
  let required := (word "input_extent").xor (word "maximum_difference")
  let nextGas := if hasMemoryCall then word "memory_gas" else word "available_gas"
  let nextExtent := if memoryCase == .anySuccessful then
      (word "old_extent").xor (word "complete_extent_difference")
    else if hasMemoryCall then required else word "old_extent"
  let nextHot := (((word "height_hot").xor (word "available_gas")).xor nextGas).xor
    (((word "old_extent").xor nextExtent).scale (2 ^ 43))
  let packet : CallProtocol.Prepared := {
    run := word "run",callTicket := word "clock",clock := word "clock_next",opcode,
    parentFrame := word "frame",parentCode := word "code",parentPC := word "pc_next",parentHot := nextHot,
    parentCodeSize := word "code_size",parentDispatch := if nextFault then literal 65536 else word "fetched",
    storageContext := StorageContext.payload,
    target := ⟨word "target_word_0",word "target_word_1",word "target_high"⟩,
    requestedGas := request.value,explicitValue := Word256.zero,
    inputOffset := input.offset,inputLength := input.count,
    outputOffset := output.offset,outputLength := output.count,failed := literal 0 }
  let arguments := #[Word256.ofPrefix "requested_gas",Word256.ofPrefix "target_word"] ++
    (if valueArguments then #[Word256.zero] else #[]) ++
    #[Word256.ofPrefix "input_offset",countWord "input",Word256.ofPrefix "output_offset",countWord "output"]
  let mut inputs := executionInputs ++ #[named "source_opcode"
    (if valueArguments then "Checked CALL or CALLCODE opcode sharing the seven-argument layout"
      else "Checked DELEGATECALL or STATICCALL opcode sharing the six-argument layout")] ++
    limbInputs "requested_gas" "Actual full 256-bit requested gas argument" ++
    limbInputs "target_word" "Actual full EVM target word; address uses its low 160 bits" ++
    limbInputs "input_offset" "Actual full calldata byte-offset stack word, ignored only for empty input" ++
    #[named "input_length" "Actual calldata byte length, with literal-zero high stack limbs"] ++
    limbInputs "output_offset" "Actual full output byte-offset stack word, ignored only for empty output" ++
    #[named "output_length" "Actual output byte capacity, with literal-zero high stack limbs"] ++
    StorageContext.payloadInputs ++ limbInputs "code_word" "Actual padded successor code word" ++
    #[named "storage_context_time" "Previous timestamp of the actual parent storage-context field",
      named "code_time" "Previous timestamp of the actual successor code word"] ++
    (Array.range argumentCount).map (fun index =>
      named s!"argument_time_{index}" s!"Previous timestamp of CALL argument {index}, counted from the top")
  let mut instructions := lookup.instructions ++ input.instructions ++ output.instructions ++ request.instructions ++ #[
    instruction "target_high" "Target address bits 128 through 159; higher EVM target bits are intentionally ignored"
      (.slice (word "target_word_2") 0 32),
    instruction "available_gas" "Remaining gas before immediate memory charging" (.slice (word "hot") 0 32),
    instruction "old_extent" "Previously paid memory extent in words" (.slice (word "hot") 43 21),
    instruction "height" "Current EVM stack height" (.slice (word "hot") 32 11),
    instruction "height_limit" "The incoming stack height is at most 1024"
      (.sub64 (literal 1024) (word "height") (some false)),
    instruction "height_hot" "Reserve one result slot while removing the remaining arguments"
      (.sub64 (word "hot") (literal ((argumentCount - 1) * 2 ^ 32)) (some false)),
    instruction "clock_next" "Next phase follows the actual CALL opcode timestamp"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Cached parent PC after the actual successor fetch"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "pc_low" "Byte offset in the padded successor code word" (.slice (word "pc") 0 5),
    instruction "fetched" "Actual successor byte, using CodeByte's little-endian word convention"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "context_order" "Parent storage-context access strictly advances its timestamp"
      (.sub64 (word "storage_context_time") (word "clock") (some true)),
    instruction "code_order" "Successor code access strictly advances its timestamp"
      (.sub64 (word "code_time") (word "clock") (some true))] ++ defined.instructions
  let mut assertions := lookup.assertions ++ input.assertions ++ output.assertions ++ defined.assertions ++
    #[.equal defined.isDefined (literal (if nextFault then 0 else 1))]
  let mut calls := #[]
  if hasMemoryCall then
    inputs := inputs.push (named "memory_gas" "Actual memory_expand returned remaining gas")
    instructions := instructions ++ #[
      instruction "output_is_larger" "Compare the two complete rounded extents"
        (.lessThan #[input.extent] #[output.extent]),
      instruction "maximum_difference" "Select the larger extent without an extra maximum result word"
        (.fieldMul (word "output_is_larger") (input.extent.xor output.extent))]
    if memoryCase == .anySuccessful then
      instructions := instructions ++ #[
        instruction "range_exceeds_old_extent" "Compare the full requested extent with the paid extent"
          (.lessThan #[word "old_extent"] #[required]),
        instruction "complete_extent_difference" "Select max(old extent, input extent, output extent)"
          (.fieldMul (word "range_exceeds_old_extent") ((word "old_extent").xor required))]
    else
      instructions := instructions.push (instruction "strict_growth" "This conformation strictly increases the paid extent"
        (.sub64 (word "old_extent") required (some true)))
    calls := #[{
      callee := "memory_expand"
      arguments := #[word "available_gas",word "old_extent",literal 0,literal 0,literal 0,literal 0,
        nextExtent.scale 32,literal 0,literal 0,literal 0]
      results := #[nextGas,nextExtent] }]
  else
    instructions := instructions ++ #[
      instruction "input_within" "The paid extent covers the complete calldata range"
        (.sub64 (word "old_extent") input.extent (some false)),
      instruction "output_within" "The paid extent covers the complete parent output range"
        (.sub64 (word "old_extent") output.extent (some false))]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let mut receives := #[control opcode (word "clock") (word "pc") (word "hot"),
    memory 4 (word "frame") (literal 0x102) (word "storage_context_time") StorageContext.payload,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[packet.message,
    memory 4 (word "frame") (literal 0x102) (word "clock") StorageContext.payload,
    memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")]
  for index in [:argumentCount] do
    instructions := instructions ++ #[
      instruction s!"argument_index_{index}" "Actual stack index below the incoming height; underflow forbidden"
        (.sub64 (word "height") (literal (index + 1)) (some false)),
      instruction s!"argument_order_{index}" "Actual argument history strictly advances its timestamp"
        (.sub64 (word s!"argument_time_{index}") (word "clock") (some true))]
    let value := arguments[index]?.getD Word256.zero
    receives := receives.push (memory 3 (word "frame") (word s!"argument_index_{index}")
      (word s!"argument_time_{index}") value)
    sends := sends.push (memory 3 (word "frame") (word s!"argument_index_{index}")
      (word "clock") (if index + 1 = argumentCount then Word256.zero else value))
  let suffix := if nextFault then "completed_next_fault" else if memoryCase == .grow then "grow" else "within"
  return {
    name := if valueArguments then
        s!"opcode_family_CALL_0xF1__CALLCODE_0xF2_prepare_zero_value_{suffix}"
      else s!"opcode_family_DELEGATECALL_0xF4__STATICCALL_0xFA_prepare_{suffix}"
    inputs,instructions,assertions,calls,outputs := #[],receives,sends }

def source (valueArguments grow : Bool) : Except String Source :=
  build valueArguments (if grow then .grow else .within) false

/-- A rare completed-next-fault body shares empty/within/grow through the
actual memory_expand call. Forwarding and child execution retain their real
gas; only the eventual parent resumption discards it for shared fault. -/
def completedNextFault (valueArguments : Bool) : Except String Source :=
  build valueArguments .anySuccessful true

def components : Except String (Array Source) := do
  return #[← source true false,← source true true,← source false false,← source false true,
    ← completedNextFault true,← completedNextFault false]

end ZkEvm.WordDsl.CallPrepareZero
