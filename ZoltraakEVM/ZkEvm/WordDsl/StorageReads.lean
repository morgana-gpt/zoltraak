import ZkEvm.WordDsl.StorageJournal

/-! Transient storage loads use an inline KV history pair. No independent
KV read component, guessed return value or recursive host call is introduced.
The frame's authenticated field 0x102 supplies the owner, persistent epoch and transaction scope.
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
      StorageContext.transientHistory (Word256.ofPrefix "stack_top")
        (word "storage_value_time") (Word256.ofPrefix "storage_value")]
    extraSends := #[
      StorageContext.history (word "clock"),
      StorageContext.transientHistory (Word256.ofPrefix "stack_top")
        (word "clock") (Word256.ofPrefix "storage_value")] }

/-- Warm and cold successful SLOAD are separate conformations of the same
opcode byte. The warm-bit history itself selects which one can match. -/
def persistentLoad (cold : Bool) : Source := Id.run do
  let key := Word256.ofPrefix "stack_top"
  let value := Word256.ofPrefix "storage_value"
  let warmBefore : Word256 := if cold then Word256.zero else ⟨literal 1,literal 0,literal 0,literal 0⟩
  let warmAfter : Word256 := ⟨literal 1,literal 0,literal 0,literal 0⟩
  return unary s!"opcode_SLOAD_0x54_{if cold then "cold" else "warm"}" (literal 0x54)
    (literal (if cold then 2100 else 100)) {
    extraInputs := StorageContext.inputs ++ limbInputs "storage_value" "Current persistent storage value" ++ #[
      named "storage_value_time" "Previous timestamp of the persistent storage key",
      named "storage_warm_time" "Previous timestamp of the slot-warmth key"] ++
      (if cold then StorageJournal.inputs else #[])
    instructions := StorageContext.instructions ++ #[
      instruction "storage_value_difference" "Persistent storage timestamp is strictly earlier than this opcode"
        (.sub64 (word "storage_value_time") (word "clock") (some true)),
      instruction "storage_warm_difference" "Slot-warmth timestamp is strictly earlier than this opcode"
        (.sub64 (word "storage_warm_time") (word "clock") (some true))] ++
      (if cold then StorageJournal.instructions else #[])
    assertions := StorageContext.assertions
    result := value
    extraReceives := #[
      StorageContext.history (word "storage_context_time"),
      StorageContext.persistentHistory key (word "storage_value_time") value,
      StorageContext.warmthHistory key (word "storage_warm_time") warmBefore] ++
      (if cold then StorageJournal.receives else #[])
    extraSends := #[
      StorageContext.history (word "clock"),
      StorageContext.persistentHistory key (word "clock") value,
      StorageContext.warmthHistory key (word "clock") warmAfter] ++
      (if cold then StorageJournal.sends .warmth key Word256.zero else #[]) }

def components : Array Source := #[transientLoad,persistentLoad false,persistentLoad true]

end ZkEvm.WordDsl.StorageReads
