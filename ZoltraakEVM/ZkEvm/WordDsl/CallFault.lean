import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.StorageContext

/-! Shared exceptional CALL-family preparation. Stack failure never reads
arguments or requests a quote. Stack-valid memory failure authenticates
only the ranges actually used by its output-first quote sequence. Actual
memory_quote receipts establish failure; no native pricing predicate is
substituted for those calls. These sources neither reserve a result nor
perform account lookup.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallFault
open StackStep

private def label : String := "opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA"

private def opcode := word "source_opcode"

private def opcodeInputs : Array NamedWord :=
  executionInputs ++ #[named "source_opcode" "Actual checked CALL-family opcode"]

private def opcodeLookup : Except String OpcodeSet.Fragment :=
  OpcodeSet.fragment "fault_opcode" opcode #[0xf1,0xf2,0xf4,0xfa]

private def argumentCount (lookup : OpcodeSet.Fragment) : Expr :=
  (literal 6).xor ((lookup.selector 0xf1).xor (lookup.selector 0xf2))

private def exceptionalControl : Array Expr :=
  control (literal 65536) (word "clock_next") (word "pc")
    ((word "hot").xor (word "remaining_gas"))

private def clockInstructions : Array Instruction := #[
  instruction "positive_clock" "Faulting opcode timestamps are positive"
    (.sub64 (word "clock") (literal 1) (some false)),
  instruction "clock_next" "Timestamp after the exceptional opcode attempt"
    (.add64 (word "clock") (literal 1) (some false))]

/-- Underflow and height above 1024 are disjoint, so XOR of their canonical
flags is their OR. No argument history or memory quote is needed. -/
def stackFailure : Except String Source := do
  let lookup ← opcodeLookup
  return {
    name := label ++ "_source_fault"
    inputs := opcodeInputs
    instructions := lookup.instructions ++ #[
      instruction "stack_height" "Incoming CALL-family stack height" (.slice (word "hot") 32 11),
      instruction "remaining_gas" "Gas discarded by source failure" (.slice (word "hot") 0 32),
      instruction "stack_too_short" "Canonical flag for the exact six- or seven-argument underflow"
        (.lessThan #[word "stack_height"] #[argumentCount lookup]),
      instruction "stack_too_tall" "Canonical flag for height above 1024"
        (.lessThan #[literal 1024] #[word "stack_height"])] ++ clockInstructions
    assertions := lookup.assertions ++ #[(Assertion.equal
      ((word "stack_too_short").xor (word "stack_too_tall")) (literal 1))]
    outputs := #[]
    receives := #[control opcode (word "clock") (word "pc") (word "hot")]
    sends := #[exceptionalControl] }

private def rangeInputs (registerPrefix : String) : Array NamedWord :=
  limbInputs s!"{registerPrefix}_offset" s!"Full attempted {registerPrefix} byte offset" ++
  limbInputs s!"{registerPrefix}_length" s!"Full attempted {registerPrefix} byte length" ++ #[
    named s!"{registerPrefix}_offset_time" s!"Previous timestamp of the actual {registerPrefix} offset cell",
    named s!"{registerPrefix}_length_time" s!"Previous timestamp of the actual {registerPrefix} length cell"]

/-- Output failure uses only its actual range. Input failure additionally
binds a successful output quote before requesting the failed input quote.
All lengths/offsets retain their complete four-limb stack values, including
geometry failures and arbitrary offsets in an empty output range.
-/
def memoryFailure (inputFails : Bool) : Except String Source := do
  let lookup ← opcodeLookup
  let outputOffset := Word256.ofPrefix "output_offset"
  let outputLength := Word256.ofPrefix "output_length"
  let inputOffset := Word256.ofPrefix "input_offset"
  let inputLength := Word256.ofPrefix "input_length"
  let mut inputs := opcodeInputs ++ rangeInputs "output" ++ #[
    named "quoted_extent" "Only advice result of the actual failed quote; never permission to continue"]
  let mut instructions := lookup.instructions ++ #[
    instruction "stack_height" "Incoming CALL-family stack height" (.slice (word "hot") 32 11),
    instruction "remaining_gas" "Actual gas supplied to the first quote" (.slice (word "hot") 0 32),
    instruction "paid_extent" "Actual previously paid memory extent" (.slice (word "hot") 43 21),
    instruction "height_limit" "Incoming height is at most 1024"
      (.sub64 (literal 1024) (word "stack_height") (some false)),
    instruction "output_length_index" "The final argument exists under the exact six/seven-argument layout"
      (.sub64 (word "stack_height") (argumentCount lookup) (some false)),
    instruction "output_offset_index" "Actual output-offset stack index"
      (.add64 (word "output_length_index") (literal 1) (some false)),
    instruction "output_offset_order" "Actual output-offset timestamp strictly advances"
      (.sub64 (word "output_offset_time") (word "clock") (some true)),
    instruction "output_length_order" "Actual output-length timestamp strictly advances"
      (.sub64 (word "output_length_time") (word "clock") (some true))] ++ clockInstructions
  let mut receives := #[control opcode (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "output_offset_index") (word "output_offset_time") outputOffset,
    memory 3 (word "frame") (word "output_length_index") (word "output_length_time") outputLength]
  let mut sends := #[exceptionalControl,
    memory 3 (word "frame") (word "output_offset_index") (word "clock") outputOffset,
    memory 3 (word "frame") (word "output_length_index") (word "clock") outputLength]
  let outputArguments := #[word "remaining_gas",word "paid_extent"] ++ outputOffset.toArray ++ outputLength.toArray
  let mut calls : Array Call := #[]
  if inputFails then
    inputs := inputs ++ rangeInputs "input" ++ #[
      named "output_gas" "Actual remaining gas returned by the successful output quote",
      named "output_extent" "Actual paid extent returned by the successful output quote"]
    instructions := instructions ++ #[
      instruction "input_length_index" "Actual input-length stack index"
        (.add64 (word "output_length_index") (literal 2) (some false)),
      instruction "input_offset_index" "Actual input-offset stack index"
        (.add64 (word "output_length_index") (literal 3) (some false)),
      instruction "input_offset_order" "Actual input-offset timestamp strictly advances"
        (.sub64 (word "input_offset_time") (word "clock") (some true)),
      instruction "input_length_order" "Actual input-length timestamp strictly advances"
        (.sub64 (word "input_length_time") (word "clock") (some true))]
    receives := receives ++ #[
      memory 3 (word "frame") (word "input_offset_index") (word "input_offset_time") inputOffset,
      memory 3 (word "frame") (word "input_length_index") (word "input_length_time") inputLength]
    sends := sends ++ #[
      memory 3 (word "frame") (word "input_offset_index") (word "clock") inputOffset,
      memory 3 (word "frame") (word "input_length_index") (word "clock") inputLength]
    calls := #[{
      callee := "memory_quote",arguments := outputArguments
      results := #[word "output_gas",word "output_extent",literal 0] },{
      callee := "memory_quote"
      arguments := #[word "output_gas",word "output_extent"] ++ inputOffset.toArray ++ inputLength.toArray
      results := #[literal 0,word "quoted_extent",literal 1] }]
  else
    calls := #[{
      callee := "memory_quote",arguments := outputArguments
      results := #[literal 0,word "quoted_extent",literal 1] }]
  return {
    name := label ++ (if inputFails then "_input_memory_fault" else "_output_memory_fault")
    inputs,instructions,assertions := lookup.assertions,calls,outputs := #[],receives,sends }

/-- Only CALL with a nonzero amount is forbidden by inherited static mode.
CALLCODE is not included in this rule. Stack validity is checked before the
actual value/context reads; no quote or account access is performed. -/
def staticValue : Source := Id.run do
  let value := Word256.ofPrefix "call_value"
  let mut combined := value.limb0
  let mut nonzeroInstructions := #[]
  for limb in [1:4] do
    let next := value.toArray[limb]?.getD (literal 0)
    let name := s!"value_overlap_{limb}"
    nonzeroInstructions := nonzeroInstructions.push (instruction name
      "Conjunction for the exact OR of every call-value bit" (.and64 combined next))
    combined := (combined.xor next).xor (word name)
  return {
    name := "opcode_CALL_0xF1_static_value_fault"
    inputs := executionInputs ++ limbInputs "call_value" "Actual full nonzero CALL amount" ++
      StorageContext.payloadInputs ++ #[
        named "value_time" "Previous timestamp of the actual CALL value stack cell",
        named "context_time" "Previous timestamp of the actual parent storage-context field"]
    instructions := #[
      instruction "stack_height" "Incoming CALL stack height" (.slice (word "hot") 32 11),
      instruction "remaining_gas" "Gas discarded by the static-value violation" (.slice (word "hot") 0 32),
      instruction "height_limit" "Incoming stack height is at most 1024"
        (.sub64 (literal 1024) (word "stack_height") (some false)),
      instruction "last_argument_index" "All seven CALL arguments exist"
        (.sub64 (word "stack_height") (literal 7) (some false)),
      instruction "value_index" "Actual third-from-top CALL value stack cell"
        (.add64 (word "last_argument_index") (literal 4) (some false)),
      instruction "is_static" "Actual static flag from packed field 0x102"
        (.slice StorageContext.payload.limb2 32 1),
      instruction "value_order" "Actual value-cell timestamp strictly advances"
        (.sub64 (word "value_time") (word "clock") (some true)),
      instruction "context_order" "Actual context-field timestamp strictly advances"
        (.sub64 (word "context_time") (word "clock") (some true)),
      instruction "clock_next" "Timestamp after the static-value failure"
        (.add64 (word "clock") (literal 1) (some false))] ++ nonzeroInstructions ++ #[
      instruction "value_is_zero" "Canonical zero test of every one of the 256 amount bits"
        (.isZero64 combined)]
    assertions := #[.equal (word "is_static") (literal 1), .equal (word "value_is_zero") (literal 0)]
    outputs := #[]
    receives := #[control (literal 0xf1) (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "value_index") (word "value_time") value,
      memory 4 (word "frame") (literal 0x102) (word "context_time") StorageContext.payload]
    sends := #[exceptionalControl,
      memory 3 (word "frame") (word "value_index") (word "clock") value,
      memory 4 (word "frame") (literal 0x102) (word "clock") StorageContext.payload] }

def components : Except String (Array Source) := do
  return #[← stackFailure,← memoryFailure false,← memoryFailure true,staticValue]

end ZkEvm.WordDsl.CallFault
