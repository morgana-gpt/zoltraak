import ZkEvm.WordDsl.StackStep

/-! BLOCKHASH and BLOBHASH replace one stack word with an indexed
readonly environment value. The full 256-bit key and limit participate in
their comparisons. Invalid indices return zero and leave the history pair
identical, so they require no fabricated authenticated lookup. Current
block number / blob count are separate authenticated environment fields.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.IndexedEnvironment
open StackStep

private def history (blockHash : Bool) (timestamp : Expr) : Array Expr :=
  #[literal 1, literal (if blockHash then 18 else 19), literal 0, literal 0, literal 0, word "run"] ++
    (Word256.ofPrefix "stack_top").toArray ++ #[timestamp] ++
    (Word256.ofPrefix "history_value").toArray

private def indexInstructions (blockHash : Bool) : Array Instruction := Id.run do
  let index := (Word256.ofPrefix "stack_top").toArray
  let limit := (Word256.ofPrefix "environment_limit").toArray
  if !blockHash then
    return #[instruction "valid_index" "Canonical unsigned blob index/count comparison"
      (.lessThan index limit)]
  return #[
    ⟨(Array.range 4).map (fun limb => named s!"block_distance_{limb}"
      s!"Modular block-number minus requested-key distance, limb {limb}"),
      .addChain limit index true⟩,
    instruction "key_precedes_current" "Requested block number is strictly before current block"
      (.lessThan index limit),
    instruction "distance_below_257" "Unsigned full-width block distance is at most 256"
      (.lessThan (Word256.ofPrefix "block_distance").toArray
        #[literal 257, literal 0, literal 0, literal 0]),
    instruction "valid_index" "Canonical conjunction selecting the preceding 256 blocks"
      (.fieldMul (word "key_precedes_current") (word "distance_below_257"))]

def source (blockHash : Bool) : Source := Id.run do
  let opcode := if blockHash then 0x40 else 0x49
  let limitKey := if blockHash then 0x43 else 0x49
  let mut instructions := indexInstructions blockHash
  for limb in [:4] do
    instructions := instructions.push (instruction s!"history_result_{limb}"
      s!"Indexed history value or zero, little-endian limb {limb}"
      (.fieldMul (word "valid_index") (word s!"history_value_{limb}")))
  instructions := instructions ++ #[
    instruction "limit_difference" "Current environment limit timestamp must be strictly earlier"
      (.sub64 (word "limit_time") (word "clock") (some true)),
    instruction "history_is_earlier" "Canonical indexed-history timestamp comparison"
      (.lessThan #[word "history_time"] #[word "clock"]),
    instruction "history_time_difference" "Update indexed history only on a valid index"
      (.fieldMul (word "valid_index") ((word "history_time").xor (word "clock")))]
  return unary
    (if blockHash then "opcode_BLOCKHASH_0x40_variant_1" else "opcode_BLOBHASH_0x49_variant_1")
    (literal opcode) (literal (if blockHash then 20 else 3)) {
      extraInputs := limbInputs "environment_limit" "Current block number or blob count" ++
        limbInputs "history_value" "Indexed readonly environment value" ++ #[
          named "limit_time" "Previous timestamp of the current environment limit",
          named "history_time" "Previous timestamp of the indexed history entry"]
      instructions
      assertions := #[.fieldMul (word "valid_index")
        ((word "history_is_earlier").xor (literal 1)) (literal 0)]
      result := Word256.ofPrefix "history_result"
      extraReceives := #[
        memory 6 (word "run") (literal limitKey) (word "limit_time") (Word256.ofPrefix "environment_limit"),
        history blockHash (word "history_time")]
      extraSends := #[
        memory 6 (word "run") (literal limitKey) (word "clock") (Word256.ofPrefix "environment_limit"),
        history blockHash ((word "history_time").xor (word "history_time_difference"))] }

def components : Array Source := #[source true, source false]

end ZkEvm.WordDsl.IndexedEnvironment
