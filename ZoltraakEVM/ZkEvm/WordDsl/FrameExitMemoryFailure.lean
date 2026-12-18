import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.FrameProtocol

/-! Stack-valid RETURN/REVERT memory failure, with a real memory_quote
receipt. The gas0/failed1 results are fixed literals; only the quote extent
is advice. The caller authenticates both stack arguments and keeps this pricing
receipt explicit; it covers unfunded and full-width geometry failure.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.FrameExitMemoryFailure
open StackStep

/-- Stack-valid exceptional memory failure. The helper's real receipt
binds the full offset/length and its known zero-gas/failed results. The
extent is the only otherwise unused advice required by that fixed ABI. -/
def source : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "exit_opcode" opcode #[0xf3,0xfd]
  let offset := Word256.ofPrefix "stack_offset"
  let length := Word256.ofPrefix "stack_length"
  return {
    name := "opcode_family_RETURN_0xF3__REVERT_0xFD_memory_fault"
    inputs := executionInputs ++ limbInputs "stack_offset" "Full attempted return offset" ++
      limbInputs "stack_length" "Full attempted return length" ++ #[
        named "source_opcode" "Checked RETURN or REVERT opcode",
        named "length_time" "Previous return-length timestamp",
        named "offset_time" "Previous return-offset timestamp",
        named "quoted_extent" "Only advice result of the actual failed memory quote"]
    instructions := lookup.instructions ++ #[
      instruction "stack_height" "Incoming frame-exit stack height" (.slice (word "hot") 32 11),
      instruction "length_index" "Authenticated return-length stack index"
        (.sub64 (word "stack_height") (literal 2) (some false)),
      instruction "height_bound_difference" "Stack height at most 1024"
        (.sub64 (literal 1024) (word "stack_height") (some false)),
      instruction "offset_index" "Authenticated return-offset stack index"
        (.add64 (word "length_index") (literal 1) (some false)),
      instruction "remaining_gas" "Actual gas supplied to the failed quote" (.slice (word "hot") 0 32),
      instruction "paid_extent" "Actual paid memory supplied to the failed quote" (.slice (word "hot") 43 21),
      instruction "length_difference" "Previous length timestamp is strictly earlier"
        (.sub64 (word "length_time") (word "clock") (some true)),
      instruction "offset_difference" "Previous offset timestamp is strictly earlier"
        (.sub64 (word "offset_time") (word "clock") (some true)),
      instruction "clock_next" "Timestamp of exceptional frame halt"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := lookup.assertions
    outputs := #[]
    receives := #[
      control opcode (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "length_index") (word "length_time") length,
      memory 3 (word "frame") (word "offset_index") (word "offset_time") offset]
    sends := #[
      FrameProtocol.halt (word "run") (word "frame") (word "clock_next") (literal 2)
        (literal 0) (literal 0) (literal 0) (literal 0),
      memory 3 (word "frame") (word "length_index") (word "clock") length,
      memory 3 (word "frame") (word "offset_index") (word "clock") offset]
    calls := #[{
      callee := "memory_quote"
      arguments := #[word "remaining_gas",word "paid_extent"] ++ offset.toArray ++ length.toArray
      results := #[literal 0,word "quoted_extent",literal 1] }] }

def components : Except String (Array Source) := do return #[← source]

end ZkEvm.WordDsl.FrameExitMemoryFailure
