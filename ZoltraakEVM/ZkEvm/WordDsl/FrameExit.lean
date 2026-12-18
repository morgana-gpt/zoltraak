import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.FrameProtocol

/-! RETURN and REVERT share empty, within-memory and growth bodies.
They terminate the current frame without fetching a successor opcode.
The empty body authenticates a zero length and ignores the offset. Memory
growth is charged by the explicit memory_expand pure-call receipt.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.FrameExit
open StackStep

inductive Range where
  | empty | within | grow

private def Range.label : Range → String
  | .empty => "empty" | .within => "within" | .grow => "grow"

private def Range.isEmpty : Range → Bool
  | .empty => true | _ => false

private def Range.grows : Range → Bool
  | .grow => true | _ => false

def source (range : Range) : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "exit_opcode" opcode #[0xf3,0xfd]
  let status := lookup.selector 0xfd
  let isEmpty := range.isEmpty
  let grows := range.grows
  let offset := Word256.ofPrefix "stack_offset"
  let length := if isEmpty then Word256.zero else Word256.ofPrefix "stack_length"
  let mut instructions := lookup.instructions ++ #[
    instruction "clock_next" "Timestamp at which the completed frame halts"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "stack_height" "Incoming stack height from the packed hot carrier"
      (.slice (word "hot") 32 11),
    instruction "length_index" "Second stack entry, holding the return length"
      (.sub64 (word "stack_height") (literal 2) (some false)),
    instruction "height_bound_difference" "Frame-exit stack height is at most 1024"
      (.sub64 (literal 1024) (word "stack_height") (some false)),
    instruction "remaining_gas" "Remaining gas before frame-exit memory charging"
      (.slice (word "hot") 0 32),
    instruction "length_difference" "Previous length-cell timestamp must be strictly earlier"
      (.sub64 (word "length_time") (word "clock") (some true))]
  let mut assertions := lookup.assertions
  if !isEmpty then
    instructions := instructions ++ #[
      instruction "offset_index" "Top stack entry, holding the return offset"
        (.add64 (word "length_index") (literal 1) (some false)),
      instruction "offset_difference" "Previous offset-cell timestamp must be strictly earlier"
        (.sub64 (word "offset_time") (word "clock") (some true)),
      instruction "paid_extent" "Incoming paid memory extent in 32-byte words"
        (.slice (word "hot") 43 21)]
    if grows then
      instructions := instructions.push (instruction "growth_difference"
        "The memory result belongs to the strictly growing conformation"
        (.sub64 (word "paid_extent") (word "charged_extent") (some true)))
    else
      instructions := instructions ++ #[
        instruction "positive_length_difference" "The within-memory conformation is nonempty"
          (.sub64 length.limb0 (literal 1) (some false)),
        instruction "range_end" "Complete byte offset plus length"
          (.add64 offset.limb0 length.limb0 (some false)),
        instruction "rounded_end" "Complete range end plus 31, before division by 32"
          (.add64 (word "range_end") (literal 31) (some false)),
        instruction "end_residue" "Low five rounded-end bits discarded by exact division"
          (.slice (word "rounded_end") 0 5)]
      let required := ((word "rounded_end").xor (word "end_residue")).scale (inverseBasisPower 5)
      instructions := instructions.push (instruction "paid_difference"
        "Full required extent is at most the existing paid extent"
        (.sub64 (word "paid_extent") required (some false)))
      assertions := assertions ++ #[.range offset.limb0 26,.range length.limb0 26,
        .equal offset.limb1 (literal 0),.equal offset.limb2 (literal 0),.equal offset.limb3 (literal 0),
        .equal length.limb1 (literal 0),.equal length.limb2 (literal 0),.equal length.limb3 (literal 0)]
  let mut receives := #[
    control opcode (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "length_index") (word "length_time") length]
  let halt := FrameProtocol.halt (word "run") (word "frame") (word "clock_next") status
    (if grows then word "charged_gas" else word "remaining_gas")
    (if isEmpty then literal 0 else word "frame")
    (if isEmpty then literal 0 else offset.limb0)
    (if isEmpty then literal 0 else length.limb0)
  let mut sends := #[halt,memory 3 (word "frame") (word "length_index") (word "clock") length]
  if !isEmpty then
    receives := receives.push (memory 3 (word "frame") (word "offset_index") (word "offset_time") offset)
    sends := sends.push (memory 3 (word "frame") (word "offset_index") (word "clock") offset)
  return {
    name := s!"opcode_family_RETURN_0xF3__REVERT_0xFD_{range.label}"
    inputs := executionInputs ++
      (if isEmpty then #[] else limbInputs "stack_offset" "Full return-slice offset" ++
        limbInputs "stack_length" "Full return-slice length") ++
      #[named "length_time" "Previous timestamp of the return-length stack cell",
        named "source_opcode" "Actual checked RETURN or REVERT opcode"] ++
      (if isEmpty then #[] else #[named "offset_time" "Previous timestamp of the return-offset stack cell"]) ++
      (if grows then #[named "charged_gas" "Explicit memory-call result: remaining gas",
        named "charged_extent" "Explicit memory-call result: new paid extent"] else #[])
    instructions, assertions, outputs := #[], receives, sends
    calls := if grows then #[{
      callee := "memory_expand"
      arguments := #[word "remaining_gas",word "paid_extent"] ++ offset.toArray ++ length.toArray
      results := #[word "charged_gas",word "charged_extent"] }] else #[] }

/-- A base stack failure does not authenticate either argument. It uses
one shared fault target and does not make a speculative pricing call. -/
def stackFailure : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "exit_opcode" opcode #[0xf3,0xfd]
  return {
    name := "opcode_family_RETURN_0xF3__REVERT_0xFD_source_fault"
    inputs := executionInputs ++ #[named "source_opcode" "Checked RETURN or REVERT opcode"]
    instructions := lookup.instructions ++ #[
      instruction "stack_height" "Incoming frame-exit stack height" (.slice (word "hot") 32 11),
      instruction "remaining_gas" "Gas discarded by exceptional failure" (.slice (word "hot") 0 32),
      instruction "stack_too_short" "Canonical frame-exit underflow flag"
        (.lessThan #[word "stack_height"] #[literal 2]),
      instruction "stack_too_tall" "Canonical invalid-height flag"
        (.lessThan #[literal 1024] #[word "stack_height"]),
      instruction "positive_clock_difference" "Source-fault timestamp is positive"
        (.sub64 (word "clock") (literal 1) (some false)),
      instruction "clock_next" "Timestamp after the failed frame-exit attempt"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := lookup.assertions ++ #[
      .equal ((word "stack_too_short").xor (word "stack_too_tall")) (literal 1)]
    outputs := #[]
    receives := #[control opcode (word "clock") (word "pc") (word "hot")]
    sends := #[control (literal 65536) (word "clock_next") (word "pc")
      ((word "hot").xor (word "remaining_gas"))] }

def components : Except String (Array Source) := do
  return #[← source .empty,← source .within,← source .grow,← stackFailure]

end ZkEvm.WordDsl.FrameExit
