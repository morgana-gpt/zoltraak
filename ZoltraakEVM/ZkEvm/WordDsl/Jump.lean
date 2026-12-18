import ZkEvm.WordDsl.StackStep

/-! Taken jumps query one cell in the precomputed JUMPDEST bitmap; no
execution-time code scan is performed. JUMPI keeps one successful body for
both branches. Its canonical taken flag chooses bitmap namespace 1 or raw
code namespace 5, the queried PC, and the successor opcode. Resource
initialization authenticates the bitmap cell's zero upper payload limbs.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Jump
open StackStep

private def payload (conditional : Bool) : Word256 :=
  if conditional then Word256.ofPrefix "code_word"
  else ⟨word "bitmap_word", literal 0, literal 0, literal 0⟩

private def takenFlag : Expr := (word "condition_zero").xor (literal 1)

private def history (conditional : Bool) (queryPC timestamp : Expr) : Array Expr :=
  let space := if conditional then (literal 5).xor (takenFlag.scale 4) else literal 1
  let index := (queryPC.xor (word "query_offset")).scale (inverseBasisPower 5)
  #[literal 1, space, word "code", index, timestamp] ++ (payload conditional).toArray

private def conditionInstructions : Array Instruction := #[
  instruction "condition_and_01" "Conjunction for the first condition-limb OR"
    (.and64 (word "stack_condition_0") (word "stack_condition_1")),
  instruction "condition_and_012" "Conjunction for the second condition-limb OR"
    (.and64 (((word "stack_condition_0").xor (word "stack_condition_1")).xor
      (word "condition_and_01")) (word "stack_condition_2")),
  instruction "condition_and_0123" "Conjunction for the final condition-limb OR"
    (.and64 ((((word "stack_condition_0").xor (word "stack_condition_1")).xor
      (word "condition_and_01")).xor ((word "stack_condition_2").xor
      (word "condition_and_012"))) (word "stack_condition_3")),
  instruction "condition_zero" "Canonical flag that all four condition limbs are zero"
    (.isZero64 (((((word "stack_condition_0").xor (word "stack_condition_1")).xor
      ((word "condition_and_01").xor (word "stack_condition_2"))).xor
      ((word "condition_and_012").xor (word "stack_condition_3"))).xor
      (word "condition_and_0123"))),
  instruction "query_difference" "Select destination on a taken branch, current PC otherwise"
    (.fieldMul takenFlag ((word "stack_target_0").xor (word "pc"))),
  instruction "target_in_bounds" "Canonical unsigned destination/code-size comparison"
    (.lessThan #[word "stack_target_0"] #[word "code_size"])]

private def build (conditional : Bool) : Source := Id.run do
  let opcode := if conditional then 0x57 else 0x56
  let cost := if conditional then 10 else 8
  let charge := cost + (if conditional then 2 else 1) * 2 ^ 32
  let taken := if conditional then takenFlag else literal 1
  let queryPC := if conditional then (word "pc").xor (word "query_difference") else word "stack_target_0"
  let mut instructions := if conditional then conditionInstructions else #[
    instruction "target_bound_difference" "Taken destination must be below semantic code size"
      (.sub64 (word "stack_target_0") (word "code_size") (some true))]
  instructions := instructions ++ #[
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "hot_next" "Immediate gas charge and consumed stack entries"
      (.sub64 (word "hot") (literal charge) (some false)),
    instruction "successor_height" "Stack height after consuming jump arguments"
      (.slice (word "hot_next") 32 11)] ++
    (if conditional then #[instruction "top_index" "Previous top index; height at most 1024"
      (.add64 (word "successor_height") (literal 1) (some false))] else #[]) ++ #[
    instruction "pc_next" "Byte address after the chosen successor; overflow forbidden"
      (.add64 queryPC (literal 1) (some false)),
    instruction "query_offset" "Bit or byte position within the queried 32-byte block"
      (.slice queryPC 0 5),
    Instruction.shift64
      (named "bitmap_shifted" "Bitmap shifted to the queried destination bit")
      (named "bitmap_mask" "Low-prefix mask for the bounded bitmap shift")
      (named "bitmap_retained" "Retained bitmap bits for the bounded shift")
      (payload conditional).limb0 (word "query_offset") .right,
    instruction "destination_bit" "Precomputed JUMPDEST membership bit"
      (.slice (word "bitmap_shifted") 0 1),
    instruction "top_difference" "Previous target-cell timestamp must be strictly earlier"
      (.sub64 (word "top_time") (word "clock") (some true)),
    instruction "code_difference" "Previous queried-code timestamp must be strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true))]
  if conditional then
    instructions := instructions ++ #[
      instruction "condition_difference" "Previous condition-cell timestamp must be strictly earlier"
        (.sub64 (word "condition_time") (word "clock") (some true)),
      instruction "fetched" "Fallthrough opcode from the authenticated padded code cell"
        (.codeByte (payload true).toArray ((word "query_offset").xor (literal 31))),
      instruction "fallthrough_difference" "Use the fetched byte only on the zero-condition branch"
        (.fieldMul (takenFlag.xor (literal 1)) ((word "fetched").xor (literal 0x5b)))]
  let topIndex := if conditional then word "top_index" else word "successor_height"
  let incomingCarries := ((word "hot").xor (literal (Nat.xor (2 ^ 64 - 1) charge))).xor (word "hot_next")
  let mut assertions := #[
    Assertion.and64 incomingCarries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43)),
    Assertion.range topIndex 10,
    Assertion.fieldMul taken ((word "destination_bit").xor (literal 1)) (literal 0)]
  for index in [1:4] do
    assertions := assertions.push (.fieldMul taken (word s!"stack_target_{index}") (literal 0))
  if conditional then
    assertions := assertions.push (.fieldMul taken ((word "target_in_bounds").xor (literal 1)) (literal 0))
  let mut receives := #[
    control (literal opcode) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") topIndex (word "top_time") (Word256.ofPrefix "stack_target"),
    history conditional queryPC (word "code_time")]
  let dispatch := if conditional then (literal 0x5b).xor (word "fallthrough_difference") else literal 0x5b
  let mut sends := #[
    control dispatch (word "clock_next") (word "pc_next") (word "hot_next"),
    memory 3 (word "frame") topIndex (word "clock") (Word256.ofPrefix "stack_target"),
    history conditional queryPC (word "clock")]
  if conditional then
    receives := receives.push (memory 3 (word "frame") (word "successor_height")
      (word "condition_time") (Word256.ofPrefix "stack_condition"))
    sends := sends.push (memory 3 (word "frame") (word "successor_height")
      (word "clock") (Word256.ofPrefix "stack_condition"))
  return {
    name := if conditional then "opcode_JUMPI_0x57_variant_1" else "opcode_JUMP_0x56_variant_1"
    inputs := executionInputs ++
      (if conditional then limbInputs "code_word" "Queried padded-code or bitmap cell"
       else #[named "bitmap_word" "Precomputed 32-bit jump-destination bitmap"]) ++
      limbInputs "stack_target" "Jump target" ++
      (if conditional then limbInputs "stack_condition" "JUMPI condition" else #[]) ++
      #[named "top_time" "Previous timestamp of the target stack cell",
        named "code_time" "Previous timestamp of the bitmap or padded-code cell"] ++
      (if conditional then #[named "condition_time" "Previous timestamp of the condition stack cell"] else #[])
    instructions, assertions, outputs := #[], receives, sends }

def jump : Source := build false
def jumpi : Source := build true
def components : Array Source := #[jump, jumpi]

end ZkEvm.WordDsl.Jump
