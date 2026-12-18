import ZkEvm.WordDsl.StackStep

/-! Pooled successful DUP1–DUP16 and SWAP1–SWAP16 sources.
The actual opcode byte is a checked parameter on the control channel. Depth
is derived from that byte; no predecessor guesses a conformation. Stack
reads and writes stay inline, with two history interactions and one fetch.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Stack
open StackStep

def rearrange (swap : Bool) : Source := Id.run do
  let base := if swap then 0x90 else 0x80
  let firstPrefix := if swap then "stack_top" else "stack_selected"
  let secondPrefix := if swap then "stack_selected" else "stack_destination"
  let firstTime := if swap then "top_time" else "selected_time"
  let secondTime := if swap then "selected_time" else "destination_time"
  let inputs := executionInputs ++ limbInputs "code_word" "Current padded code block" ++
    limbInputs firstPrefix (if swap then "Previous top stack value" else "Stack value copied by DUP") ++
    limbInputs secondPrefix (if swap then "Previous selected stack value" else "Previous destination-cell value") ++ #[
      named firstTime (if swap then "Previous top-cell timestamp" else "Previous selected-cell timestamp"),
      named secondTime (if swap then "Previous selected-cell timestamp" else "Previous destination-cell timestamp"),
      named "code_time" "Previous timestamp of the code cell",
      named "source_opcode" "Actual checked DUP or SWAP opcode byte"]
  let hotOperation := if swap then
      Operation.sub64 (word "hot") (literal 3) (some false)
    else Operation.add64 (word "hot") (literal (2 ^ 32 - 3)) (some false)
  let indexInstructions := if swap then #[
      instruction "first_index" "Current top-cell index; stack must be nonempty"
        (.sub64 (word "old_height") (literal 1) (some false)),
      instruction "second_index" "Selected lower-cell index; depth must fit the stack"
        (.sub64 (word "first_index") (word "depth") (some false))]
    else #[instruction "selected_index" "Cell to duplicate; depth must fit the stack"
        (.sub64 (word "old_height") (word "depth") (some false))]
  let instructions := #[
    instruction "ordinal" "Zero-based opcode depth selector; constrained below 16"
      (.sub64 (word "source_opcode") (literal base) (some false)),
    instruction "depth" "One-based stack depth selected by the opcode"
      (.add64 (word "ordinal") (literal 1) (some false)),
    instruction "old_height" "Height from the packed execution record"
      (.slice (word "hot") 32 11)] ++ indexInstructions ++ #[
    instruction "hot_next" "Three gas charged immediately; DUP adds one entry"
      hotOperation,
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "pc_low" "Byte position within the padded code block"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Fetched successor opcode byte"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction (if swap then "top_difference" else "selected_difference") "Previous stack-cell timestamp must be strictly earlier"
      (.sub64 (word firstTime) (word "clock") (some true)),
    instruction (if swap then "selected_difference" else "destination_difference") "Previous stack-cell timestamp must be strictly earlier"
      (.sub64 (word secondTime) (word "clock") (some true)),
    instruction "code_difference" "Code timestamp must be strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true))]
  let incomingCarries := if swap then
      ((word "hot").xor (literal (Nat.xor (2 ^ 64 - 1) 3))).xor (word "hot_next")
    else ((word "hot").xor (literal (2 ^ 32 - 3))).xor (word "hot_next")
  let carryMask := if swap then 2 ^ 32 else 2 ^ 32 + 2 ^ 43
  let heightBound := if swap then word "first_index" else word "old_height"
  let assertions := #[
    Assertion.range (word "ordinal") 4,
    Assertion.range heightBound 10,
    Assertion.and64 incomingCarries (literal carryMask) (literal (2 ^ 32))]
  let firstIndex := if swap then word "first_index" else word "selected_index"
  let secondIndex := if swap then word "second_index" else word "old_height"
  let firstBefore := Word256.ofPrefix firstPrefix
  let secondBefore := Word256.ofPrefix secondPrefix
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  return {
    name := if swap then "opcode_family_SWAP1_0x90_to_SWAP16_0x9F_variant_1"
      else "opcode_family_DUP1_0x80_to_DUP16_0x8F_variant_1"
    inputs, instructions, assertions, outputs := #[]
    receives := #[control (word "source_opcode") (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") firstIndex (word firstTime) firstBefore,
      memory 3 (word "frame") secondIndex (word secondTime) secondBefore,
      memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
    sends := #[control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
      memory 3 (word "frame") firstIndex (word "clock") (if swap then secondBefore else firstBefore),
      memory 3 (word "frame") secondIndex (word "clock") firstBefore,
      memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")] }

def components : Array Source := #[rearrange false, rearrange true]

end ZkEvm.WordDsl.Stack
