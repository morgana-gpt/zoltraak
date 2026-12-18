import ZkEvm.WordDsl.StorageContext

/-! Transient storage loads use an inline KV history pair. No independent
KV read component, guessed return value or recursive host call is introduced.
The frame's authenticated field 0x102 supplies the owner and generation.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StorageReads
open StackStep

def transientLoad : Source :=
  unary "opcode_TLOAD_0x5C_variant_1" (literal 0x5c) (literal 100) {
    extraInputs := StorageContext.inputs ++ limbInputs "storage_value" "Current transient storage value" ++
      #[named "storage_value_time" "Previous timestamp of the transient storage key"]
    instructions := StorageContext.instructions ++ #[
      instruction "storage_value_difference" "Transient storage timestamp is strictly earlier than this opcode"
        (.sub64 (word "storage_value_time") (word "clock") (some true))]
    assertions := StorageContext.assertions
    result := Word256.ofPrefix "storage_value"
    extraReceives := #[
      StorageContext.history (word "storage_context_time"),
      StorageContext.kvHistory 12 (Word256.ofPrefix "stack_top")
        (word "storage_value_time") (Word256.ofPrefix "storage_value")]
    extraSends := #[
      StorageContext.history (word "clock"),
      StorageContext.kvHistory 12 (Word256.ofPrefix "stack_top")
        (word "clock") (Word256.ofPrefix "storage_value")] }

def components : Array Source := #[transientLoad]

end ZkEvm.WordDsl.StorageReads
