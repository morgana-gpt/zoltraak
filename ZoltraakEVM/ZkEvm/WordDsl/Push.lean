import ZkEvm.WordDsl.WordWindow

/-! PUSH1..PUSH32 use four successful bodies, one for each public
whole-limb alignment of the first immediate byte. Width remains a checked
opcode parameter. Two checked width bits select the whole-limb part of
right alignment with eight FieldMul mux words, avoiding a 4-by-4 product
of alignment conformations. Missing immediate bytes and the successor STOP
come from the authenticated padded execution-code history.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Push
open StackStep

private def history (index timestamp : Expr) (value : Word256) : Array Expr :=
  memory 5 (word "code") index timestamp value

private def shiftedPrefix : Array Instruction × Word256 := Id.run do
  let source := Word256.ofPrefix "immediate_window_result"
  let firstBit := (word "width_word_bit_0").xor (literal 1)
  let secondBit := (word "width_word_bit_1").xor (literal 1)
  let wordAt := fun (values : Array Expr) index => (values[index]?).getD (literal 0)
  let mut instructions := #[
    instruction "width_byte_residue" "Low three bits of PUSH width minus one"
      (.slice ((word "source_opcode").xor (literal 0x60)) 0 3),
    instruction "width_word_bit_0" "First whole-limb bit of PUSH width minus one"
      (.slice ((word "source_opcode").xor (literal 0x60)) 3 1),
    instruction "width_word_bit_1" "Second whole-limb bit of PUSH width minus one"
      (.slice ((word "source_opcode").xor (literal 0x60)) 4 1)]
  let shiftResults := (Array.range 4).map (fun index =>
    named s!"prefix_shifted_{index}" s!"Residual right-aligned immediate limb {index}") ++
    #[named "prefix_mask" "One low-prefix mask shared by all four immediate limbs"] ++
    (Array.range 4).map (fun index =>
      named s!"prefix_retained_{index}" s!"Retained immediate limb {index}")
  instructions := instructions.push ⟨shiftResults,
    .shiftChain64 source.toArray (((word "width_byte_residue").xor (literal 7)).scale 8) .right none⟩
  let shifted := (Array.range 4).map fun index => word s!"prefix_shifted_{index}"
  let mut stage := #[]
  for index in [:4] do
    instructions := instructions.push (instruction s!"prefix_one_word_difference_{index}"
      s!"Conditional one-limb right shift contribution {index}"
      (.fieldMul firstBit ((wordAt shifted index).xor (wordAt shifted (index + 1)))))
    stage := stage.push ((wordAt shifted index).xor (word s!"prefix_one_word_difference_{index}"))
  let mut result := #[]
  for index in [:4] do
    instructions := instructions.push (instruction s!"prefix_two_word_difference_{index}"
      s!"Conditional two-limb right shift contribution {index}"
      (.fieldMul secondBit ((wordAt stage index).xor (wordAt stage (index + 2)))))
    result := result.push ((wordAt stage index).xor (word s!"prefix_two_word_difference_{index}"))
  return (instructions, ⟨wordAt result 0, wordAt result 1, wordAt result 2, wordAt result 3⟩)

def aligned (alignment : Fin 4) : Source := Id.run do
  let first := Word256.ofPrefix "code_first"
  let second := Word256.ofPrefix "code_second"
  let ordinal := (word "source_opcode").xor (literal 0x60)
  let window := WordWindow.fragment "immediate_window" first second (word "pc_low") alignment
  let (prefixInstructions, pushed) := shiftedPrefix
  let mut instructions := #[
    instruction "width" "Number of PUSH immediate bytes, from one through 32"
      (.add64 ordinal (literal 1) (some false)),
    instruction "pc_low" "First immediate-byte position within the padded code cell"
      (.slice (word "pc") 0 5)] ++ window.instructions ++ prefixInstructions ++ #[
    instruction "successor_pc" "Successor opcode byte address after the immediate"
      (.add64 (word "pc") (word "width") (some false)),
    instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
      (.add64 (word "successor_pc") (literal 1) (some false)),
    instruction "end_offset" "Immediate end offset across the two code cells"
      (.add64 (word "pc_low") (word "width") (some false)),
    instruction "crosses" "Canonical flag that successor fetch uses the second code cell"
      (.slice (word "end_offset") 5 1)]
  let mut fetchValues := #[]
  for index in [:4] do
    let left := (first.toArray[index]?).getD (literal 0)
    let right := (second.toArray[index]?).getD (literal 0)
    instructions := instructions.push (instruction s!"fetch_difference_{index}"
      s!"Second-code-cell contribution to successor-fetch limb {index}"
      (.fieldMul (word "crosses") (left.xor right)))
    fetchValues := fetchValues.push (left.xor (word s!"fetch_difference_{index}"))
  let fetchOffset := (word "end_offset").xor ((word "crosses").scale 32)
  instructions := instructions ++ #[
    instruction "fetched" "Successor opcode from the selected padded code cell"
      (.codeByte fetchValues (fetchOffset.xor (literal 31))),
    instruction "old_height" "Destination index from the packed execution record"
      (.slice (word "hot") 32 11),
    instruction "hot_next" "Immediate gas-three charge and one added stack entry"
      (.add64 (word "hot") (literal (2 ^ 32 - 3)) (some false)),
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "destination_difference" "Previous destination timestamp must be strictly earlier"
      (.sub64 (word "destination_time") (word "clock") (some true)),
    instruction "first_difference" "Previous first code-cell timestamp must be strictly earlier"
      (.sub64 (word "first_time") (word "clock") (some true)),
    instruction "second_is_earlier" "Canonical prior-second-code timestamp comparison"
      (.lessThan #[word "second_time"] #[word "clock"]),
    instruction "second_time_difference" "Update second history only when successor crosses cells"
      (.fieldMul (word "crosses") ((word "second_time").xor (word "clock")))]
  let incomingCarries := ((word "hot").xor (literal (2 ^ 32 - 3))).xor (word "hot_next")
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  -- The byte PC is 64 bits; its block index is at most 2^59-1.
  -- This one-block successor therefore cannot overflow a 64-bit carrier.
  instructions := instructions.push (instruction "second_index" "Padded code-cell index immediately after the first"
    (.add64 codeIndex (literal 1) (some false)))
  return {
    name := s!"opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_{alignment.val}"
    inputs := executionInputs ++ limbInputs "code_first" "First padded immediate-code cell" ++
      limbInputs "code_second" "Second padded immediate-code cell" ++
      limbInputs "stack_destination" "Previous destination stack value" ++ #[
        named "source_opcode" "Actual checked PUSH opcode byte",
        named "destination_time" "Previous destination timestamp",
        named "first_time" "Previous first-code timestamp",
        named "second_time" "Previous second-code timestamp"]
    instructions
    assertions := window.assertions ++ #[
      .range ordinal 5,
      .range (word "old_height") 10,
      .and64 incomingCarries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32)),
      .fieldMul (word "crosses") ((word "second_is_earlier").xor (literal 1)) (literal 0)]
    outputs := pushed.toArray.mapIdx fun index value =>
      ⟨s!"result_limb_{index}", "Pushed immediate, little-endian limb", value⟩
    receives := #[
      control (word "source_opcode") (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "old_height") (word "destination_time") (Word256.ofPrefix "stack_destination"),
      history codeIndex (word "first_time") first,
      history (word "second_index") (word "second_time") second]
    sends := #[
      control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
      memory 3 (word "frame") (word "old_height") (word "clock") pushed,
      history codeIndex (word "clock") first,
      history (word "second_index") ((word "second_time").xor (word "second_time_difference")) second] }

def components : Array Source :=
  (#[(0 : Fin 4), 1, 2, 3]).map aligned

end ZkEvm.WordDsl.Push
