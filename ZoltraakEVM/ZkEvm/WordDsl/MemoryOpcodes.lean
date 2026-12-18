import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.WordWindow

/-! Successful memory opcodes with direct word arithmetic and history ports.
The within-paid path has no memory-charging call. The other paths carry one
explicit gas-result advice word and call the exact immediate-charge helper.
Aligned MLOAD/MSTORE use one RAM cell; checked nonzero windows use two.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.MemoryOpcodes
open StackStep

inductive Kind where
  | load | store | storeByte
  deriving DecidableEq

inductive Growth where
  | within | one | general
  deriving DecidableEq

def Kind.opcode : Kind → Nat
  | .load => 0x51 | .store => 0x52 | .storeByte => 0x53

private def Kind.mnemonic : Kind → String
  | .load => "MLOAD" | .store => "MSTORE" | .storeByte => "MSTORE8"

private def Growth.name : Growth → String
  | .within => "within" | .one => "grow_one" | .general => "grow"

private def resultWords (registerPrefix : String) (count : Nat) : Array NamedWord :=
  (Array.range count).map fun i => named s!"{registerPrefix}_{i}" s!"Result limb {i}"

private def build (kind : Kind) (window : Option (Fin 4)) (growth : Growth) : Source := Id.run do
  let isLoad := kind == .load
  let isByte := kind == .storeByte
  let split := window.isSome && !isByte
  let grows := growth != .within
  let byteCount := if isByte then 1 else 32
  let q := window.getD 0
  let first := Word256.ofPrefix "memory_first"
  let second := Word256.ofPrefix "memory_second"
  let offset := Word256.ofPrefix "stack_top"
  let value := Word256.ofPrefix "stack_lower"
  let mut inputs := #[named "run" "Execution identifier", named "frame" "Stack and RAM owner",
    named "code" "Immutable code owner", named "clock" "Current opcode timestamp",
    named "pc" "Successor byte address to fetch", named "hot" "Packed gas32, height11 and paid extent21",
    named "code_size" "Semantic code size"] ++
    limbInputs "code_word" "Padded successor code block" ++ limbInputs "stack_top" "Memory byte offset" ++
    (if isLoad then #[] else limbInputs "stack_lower" "Stored EVM value") ++
    limbInputs "memory_first" "First touched RAM word" ++
    (if split then limbInputs "memory_second" "Second touched RAM word" else #[]) ++
    #[named "top_time" "Previous offset stack-cell timestamp"] ++
    (if isLoad then #[] else #[named "lower_time" "Previous value stack-cell timestamp"]) ++
    #[named "memory_first_time" "Previous first RAM-cell timestamp"] ++
    (if split then #[named "memory_second_time" "Previous second RAM-cell timestamp"] else #[]) ++
    #[named "code_time" "Previous code-cell timestamp"]
  if grows then inputs := inputs.push (named "expanded_gas" "Explicit result of the memory charging callable")
  let heightCharge := if isLoad then 0 else 2 * 2 ^ 32
  let packedCharge := literal (3 + heightCharge)
  let mut instructions := #[
    instruction "clock_next" "Next opcode timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte following the successor fetch; no overflow" (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_charged" "Immediate base-gas and consumed-stack charge" (.sub64 (word "hot") packedCharge (some false)),
    instruction "height_next" "Stack height after this opcode" (.slice (word "hot_charged") 32 11),
    instruction "top_index" "Index of the original top stack cell"
      (if isLoad then .sub64 (word "height_next") (literal 1) (some false)
       else .add64 (word "height_next") (literal 1) (some false)),
    instruction "gas_base" "Gas after the base charge" (.slice (word "hot_charged") 0 32),
    instruction "old_extent" "Previously paid memory words" (.slice (word "hot") 43 21),
    instruction "byte_offset" "Offset within the first RAM word" (.slice offset.limb0 0 5),
    instruction "memory_index" "First RAM index" (.slice offset.limb0 5 21),
    instruction "byte_end" "Complete requested byte end rounded for division"
      (.add64 offset.limb0 (literal (byteCount + 31)) (some false)),
    instruction "required_extent" "Complete required memory extent" (.slice (word "byte_end") 5 59),
    instruction "pc_low" "Successor byte position in its code word" (.slice (word "pc") 0 5),
    instruction "fetched" "Authenticated successor opcode" (.codeByte (Word256.ofPrefix "code_word").toArray
      ((word "pc_low").xor (literal 31))),
    instruction "top_difference" "Strict offset stack timestamp" (.sub64 (word "top_time") (word "clock") (some true)),
    instruction "first_difference" "Strict first RAM timestamp" (.sub64 (word "memory_first_time") (word "clock") (some true)),
    instruction "code_difference" "Strict code timestamp" (.sub64 (word "code_time") (word "clock") (some true))]
  if !isLoad then instructions := instructions.push (instruction "lower_difference" "Strict value stack timestamp"
    (.sub64 (word "lower_time") (word "clock") (some true)))
  if split then instructions := instructions ++ #[
    instruction "second_index" "Adjacent RAM word; no overflow" (.add64 (word "memory_index") (literal 1) (some false)),
    instruction "second_difference" "Strict second RAM timestamp" (.sub64 (word "memory_second_time") (word "clock") (some true))]
  let incomingCarries := ((word "hot").xor (packedCharge.xor (literal (2 ^ 64 - 1)))).xor (word "hot_charged")
  let taps := if isLoad then 2 ^ 32 else 2 ^ 32 + 2 ^ 43
  let mut assertions := #[Assertion.and64 incomingCarries (literal taps) (literal taps),
    .range (word "top_index") 10, .range offset.limb0 26,
    .equal offset.limb1 (literal 0), .equal offset.limb2 (literal 0), .equal offset.limb3 (literal 0)]
  if grows then
    assertions := assertions ++ #[.range (word "required_extent") 21, .range (word "expanded_gas") 32]
    instructions := instructions.push (instruction "growth_difference" "Memory really grows in either charging-call path"
      (.sub64 (word "old_extent") (word "required_extent") (some true)))
  else instructions := instructions.push (instruction "within_difference" "Range covered by the paid extent"
    (.sub64 (word "old_extent") (word "required_extent") (some false)))
  let mut firstAfter := first
  let mut secondAfter := second
  let mut loaded := first
  if split && isLoad then
    let body := WordWindow.fragment "load_window" first second (word "byte_offset") q
    instructions := instructions ++ body.instructions
    assertions := assertions ++ body.assertions
    loaded := body.result
  if split && !isLoad then
    let limbs := value.toArray
    let rotatedInputs := (Array.range 4).map fun i => limbs[(i + q.val) % 4]?.getD (literal 0)
    let rotatedNames := resultWords "rotated" 4 ++ #[named "rotation_mask" "Shared residual rotation mask"] ++
      resultWords "rotation_retained" 4 ++ #[named "rotation_fill" "Wrapped low-limb contribution"]
    instructions := instructions ++ #[
      instruction "byte_in_limb" "Residual byte position" (.slice (word "byte_offset") 0 3),
      ⟨rotatedNames, .shiftChain64 rotatedInputs ((word "byte_in_limb").scale 8) .right
        (some (rotatedInputs[0]?.getD (literal 0)))⟩,
      instruction "store_suffix" "Partial first-word suffix mask"
        (.mask64 ((word "byte_in_limb").scale 8) .leftRetained)]
    assertions := assertions.push (.equal (word "byte_offset") ((literal (8 * q.val)).xor (word "byte_in_limb")))
    let boundary := 3 - q.val
    let firstBoundary := first.toArray[boundary]?.getD (literal 0)
    let secondBoundary := second.toArray[boundary]?.getD (literal 0)
    let rotatedBoundary := word s!"rotated_{boundary}"
    instructions := instructions ++ #[
      instruction "first_change" "Partial first-cell replacement" (.and64 (firstBoundary.xor rotatedBoundary) (word "store_suffix")),
      instruction "second_change" "Complementary second-cell replacement" (.and64 (secondBoundary.xor rotatedBoundary)
        ((word "store_suffix").xor (literal (2 ^ 64 - 1))))]
    let firstAt := fun i => if i < boundary then word s!"rotated_{i}"
      else if i = boundary then firstBoundary.xor (word "first_change") else first.toArray[i]?.getD (literal 0)
    let secondAt := fun i => if i > boundary then word s!"rotated_{i}"
      else if i = boundary then secondBoundary.xor (word "second_change") else second.toArray[i]?.getD (literal 0)
    firstAfter := ⟨firstAt 0, firstAt 1, firstAt 2, firstAt 3⟩
    secondAfter := ⟨secondAt 0, secondAt 1, secondAt 2, secondAt 3⟩
  if split then
    if q.val = 0 then
      instructions := instructions.push (instruction "nonzero_offset" "Canonical aligned-window exclusion" (.isZero64 (word "byte_offset")))
      assertions := assertions.push (.equal (word "nonzero_offset") (literal 0))
  else if !isByte then
    assertions := assertions.push (.equal (word "byte_offset") (literal 0))
    if !isLoad then firstAfter := value
  if isByte then
    instructions := instructions ++ #[
      instruction "byte_in_limb" "Residual byte position" (.slice (word "byte_offset") 0 3),
      instruction "stored_byte" "Only the low byte of the stored EVM value" (.slice value.limb0 0 8),
      instruction "byte_prefix_mask" "Low bits below the destination byte"
        (.mask64 (((word "byte_in_limb").xor (literal 7)).scale 8) .lowPrefix),
      instruction "positioned_byte" "Byte shifted without integer overflow or field reduction"
        (.fieldMul ((literal 1).xor ((word "byte_prefix_mask").scale 3)) (word "stored_byte"))]
    assertions := assertions.push (.equal (word "byte_offset") ((literal (8 * q.val)).xor (word "byte_in_limb")))
    let byteMask := (literal 255).xor ((word "byte_prefix_mask").xor ((word "byte_prefix_mask").scale 256))
    let selected := 3 - q.val
    let oldByteLimb := first.toArray[selected]?.getD (literal 0)
    instructions := instructions.push (instruction "byte_change" "Replace precisely one destination byte"
      (.and64 (oldByteLimb.xor (word "positioned_byte")) byteMask))
    let firstAt := fun i => if i = selected then oldByteLimb.xor (word "byte_change") else first.toArray[i]?.getD (literal 0)
    firstAfter := ⟨firstAt 0, firstAt 1, firstAt 2, firstAt 3⟩
  let newGas := if grows then word "expanded_gas" else word "gas_base"
  let newExtent := if grows then word "required_extent" else word "old_extent"
  let hotNext := ((word "hot_charged").xor ((word "gas_base").xor newGas)).xor
    (((word "old_extent").xor newExtent).scale (2 ^ 43))
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let mut receives := #[control (literal kind.opcode) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "top_index") (word "top_time") offset,
    memory 0 (word "frame") (word "memory_index") (word "memory_first_time") first,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[control (word "fetched") (word "clock_next") (word "pc_next") hotNext,
    memory 3 (word "frame") (word "top_index") (word "clock") (if isLoad then loaded else offset),
    memory 0 (word "frame") (word "memory_index") (word "clock") firstAfter,
    memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")]
  if !isLoad then
    receives := receives.push (memory 3 (word "frame") (word "height_next") (word "lower_time") value)
    sends := sends.push (memory 3 (word "frame") (word "height_next") (word "clock") value)
  if split then
    receives := receives.push (memory 0 (word "frame") (word "second_index") (word "memory_second_time") second)
    sends := sends.push (memory 0 (word "frame") (word "second_index") (word "clock") secondAfter)
  let calls := if !grows then #[] else #[{
    callee := if growth == .one then "memory_grow_one" else "memory_expand"
    arguments := if growth == .one then #[word "gas_base", word "old_extent", newExtent]
      else #[word "gas_base", word "old_extent"] ++ offset.toArray ++ #[literal byteCount, literal 0, literal 0, literal 0]
    results := #[newGas, newExtent] : Call }]
  let outputs := (if isLoad then loaded else firstAfter).toArray.mapIdx fun i v =>
    ⟨s!"result_{i}", "Loaded stack value or updated first RAM word", v⟩
  return {
    name := s!"opcode_{kind.mnemonic}_0x{if isLoad then "51" else if isByte then "53" else "52"}_{if split || isByte then s!"window_{q.val}" else "aligned"}_{growth.name}"
    inputs, instructions, assertions, outputs, receives, sends, calls }

def components : Array Source := Id.run do
  let mut result := #[]
  for kind in #[Kind.load, .store] do
    for growth in #[Growth.within, .one, .general] do
      result := result.push (build kind none growth)
      for q in (#[(0 : Fin 4), 1, 2, 3]) do result := result.push (build kind (some q) growth)
  for growth in #[Growth.within, .one, .general] do
    for q in (#[(0 : Fin 4), 1, 2, 3]) do result := result.push (build .storeByte (some q) growth)
  return result

end ZkEvm.WordDsl.MemoryOpcodes
