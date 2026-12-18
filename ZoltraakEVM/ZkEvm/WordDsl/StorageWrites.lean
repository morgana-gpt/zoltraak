import ZkEvm.WordDsl.StorageJournal

/-! Successful TSTORE uses inline stack, context, KV and journal histories.
Its static-call exclusion is an opcode-transition constraint, not a new
permission primitive. The KV namespace and header both use kind 12.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StorageWrites
open StackStep

def transientStore : Source := Id.run do
  let key := Word256.ofPrefix "stack_top"
  let newValue := Word256.ofPrefix "stack_lower"
  let previousValue := Word256.ofPrefix "storage_previous"
  let codeWords := Word256.ofPrefix "code_word"
  let charge := 100 + 2 * 2 ^ 32
  let instructions := StorageContext.instructions ++ StorageJournal.instructions ++ #[
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Charge 100 gas and remove two stack entries"
      (.sub64 (word "hot") (literal charge) (some false)),
    instruction "height_next" "Stack height after consuming key and value"
      (.slice (word "hot_next") 32 11),
    instruction "height_bound_difference" "Original stack height does not exceed 1024"
      (.sub64 (literal 1022) (word "height_next") (some false)),
    instruction "key_index" "Original top stack index"
      (.add64 (word "height_next") (literal 1) (some false)),
    instruction "pc_low" "Successor byte position in its code cell"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Successor opcode from authenticated padded code"
      (.codeByte codeWords.toArray ((word "pc_low").xor (literal 31))),
    instruction "top_difference" "Previous key-cell timestamp is strictly earlier"
      (.sub64 (word "top_time") (word "clock") (some true)),
    instruction "lower_difference" "Previous value-cell timestamp is strictly earlier"
      (.sub64 (word "lower_time") (word "clock") (some true)),
    instruction "code_difference" "Previous code-cell timestamp is strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true)),
    instruction "storage_value_difference" "Previous transient KV timestamp is strictly earlier"
      (.sub64 (word "storage_value_time") (word "clock") (some true))]
  let carries := ((word "hot").xor ((literal charge).xor (literal (2 ^ 64 - 1)))).xor (word "hot_next")
  let boundaries := literal (2 ^ 32 + 2 ^ 43)
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  return {
    name := "opcode_TSTORE_0x5D_variant_1"
    inputs := executionInputs ++ limbInputs "code_word" "Authenticated successor code cell" ++
      limbInputs "stack_top" "Storage key at the top stack index" ++
      limbInputs "stack_lower" "New transient value at the second stack index" ++ #[
        named "top_time" "Previous timestamp of the key stack cell",
        named "lower_time" "Previous timestamp of the value stack cell",
        named "code_time" "Previous timestamp of the successor code cell"] ++
      StorageContext.inputs ++ limbInputs "storage_previous" "Previous transient KV value" ++
      #[named "storage_value_time" "Previous transient KV timestamp"] ++ StorageJournal.inputs
    instructions
    assertions := StorageContext.assertions ++ #[
      .equal StorageContext.isStatic (literal 0),
      .and64 carries boundaries boundaries]
    outputs := #[]
    receives := #[
      control (literal 0x5d) (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "key_index") (word "top_time") key,
      memory 3 (word "frame") (word "height_next") (word "lower_time") newValue,
      memory 5 (word "code") codeIndex (word "code_time") codeWords,
      StorageContext.history (word "storage_context_time"),
      StorageContext.transientHistory key (word "storage_value_time") previousValue] ++ StorageJournal.receives
    sends := #[
      control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
      memory 3 (word "frame") (word "key_index") (word "clock") key,
      memory 3 (word "frame") (word "height_next") (word "clock") newValue,
      memory 5 (word "code") codeIndex (word "clock") codeWords,
      StorageContext.history (word "clock"),
      StorageContext.transientHistory key (word "clock") newValue] ++
      StorageJournal.sends .transient key previousValue }

def components : Array Source := #[transientStore]

end ZkEvm.WordDsl.StorageWrites
