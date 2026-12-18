import ZkEvm.WordDsl.StoragePricing
import ZkEvm.WordDsl.StorageContext

/-! Successful SSTORE conformations separate warmth and actual value change.
An unchanged conformation reuses the new stack value as its current KV
payload and needs neither original-value nor refund-counter advice.
A changed conformation binds exact pricing through a callable receipt.
Only actual undo records have journal payloads; no conditional 256-bit
copies or independently guessed activity flags are allocated.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.PersistentStore
open StackStep

private def stackInputs : Array NamedWord :=
  executionInputs ++ limbInputs "code_word" "Authenticated successor code cell" ++
    limbInputs "stack_top" "Persistent storage key at the top stack index" ++
    limbInputs "stack_lower" "Requested new storage value at the second stack index" ++ #[
      named "top_time" "Previous timestamp of the key stack cell",
      named "lower_time" "Previous timestamp of the new-value stack cell",
      named "code_time" "Previous timestamp of the successor code cell"]

def opcode (cold changed : Bool) : Source := Id.run do
  let key := Word256.ofPrefix "stack_top"
  let next := Word256.ofPrefix "stack_lower"
  let current := if changed then Word256.ofPrefix "storage_current" else next
  let original := Word256.ofPrefix "storage_original"
  let codeWords := Word256.ofPrefix "code_word"
  let price := if changed then word "storage_charge" else literal (if cold then 2200 else 100)
  let packedCharge := price.xor (literal (2 * 2 ^ 32))
  let warmBefore : Word256 := if cold then Word256.zero else ⟨literal 1,literal 0,literal 0,literal 0⟩
  let warmAfter : Word256 := ⟨literal 1,literal 0,literal 0,literal 0⟩
  let mut inputs := stackInputs ++ StorageContext.inputs ++ #[
    named "storage_value_time" "Previous timestamp of the current persistent value",
    named "storage_warm_time" "Previous timestamp of the slot-warmth value"]
  if changed then
    inputs := inputs ++ limbInputs "storage_current" "Current persistent value before the write" ++
      limbInputs "storage_original" "Transaction-original persistent value" ++ #[
        named "storage_original_time" "Previous timestamp of the immutable original value",
        named "storage_refund" "Signed 64-bit frame refund counter",
        named "storage_refund_time" "Previous timestamp of frame refund field 0x103",
        named "storage_charge" "Gas charge authenticated by the exact pricing helper",
        named "storage_refund_delta" "Signed delta authenticated by the exact pricing helper"]
  let mut instructions := StorageContext.instructions ++ #[
    instruction "sentry_difference" "Packed subtraction for the strict gas-greater-than-2300 sentry"
      (.sub64 (word "hot") (literal 2301) (some false)),
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Immediate exact gas charge and two consumed stack entries"
      (.sub64 (word "hot") packedCharge (some false)),
    instruction "height_next" "Stack height after consuming the storage key and new value"
      (.slice (word "hot_next") 32 11),
    instruction "height_bound_difference" "Original stack height does not exceed 1024"
      (.sub64 (literal 1022) (word "height_next") (some false)),
    instruction "key_index" "Original top stack index"
      (.add64 (word "height_next") (literal 1) (some false)),
    instruction "pc_low" "Successor byte position within its code cell"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Successor opcode from authenticated padded code"
      (.codeByte codeWords.toArray ((word "pc_low").xor (literal 31))),
    instruction "top_difference" "Previous key-cell timestamp is strictly earlier"
      (.sub64 (word "top_time") (word "clock") (some true)),
    instruction "lower_difference" "Previous new-value-cell timestamp is strictly earlier"
      (.sub64 (word "lower_time") (word "clock") (some true)),
    instruction "code_difference" "Previous code-cell timestamp is strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true)),
    instruction "storage_value_difference" "Previous persistent-value timestamp is strictly earlier"
      (.sub64 (word "storage_value_time") (word "clock") (some true)),
    instruction "storage_warm_difference" "Previous slot-warmth timestamp is strictly earlier"
      (.sub64 (word "storage_warm_time") (word "clock") (some true))]
  let carries := ((word "hot").xor (packedCharge.xor (literal (2 ^ 64 - 1)))).xor (word "hot_next")
  let boundaryMask := literal (2 ^ 32 + 2 ^ 43)
  let sentryCarries := ((word "hot").xor (literal (Nat.xor 2301 (2 ^ 64 - 1)))).xor (word "sentry_difference")
  let mut assertions := StorageContext.assertions ++ #[
    .equal StorageContext.isStatic (literal 0),
    .and64 carries boundaryMask boundaryMask,
    .and64 sentryCarries (literal (2 ^ 32)) (literal (2 ^ 32))]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let mut receives := #[
    control (literal 0x55) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "key_index") (word "top_time") key,
    memory 3 (word "frame") (word "height_next") (word "lower_time") next,
    memory 5 (word "code") codeIndex (word "code_time") codeWords,
    StorageContext.history (word "storage_context_time"),
    StorageContext.kvHistory 11 key (word "storage_value_time") current,
    StorageContext.kvHistory 13 key (word "storage_warm_time") warmBefore]
  let mut sends := #[
    control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
    memory 3 (word "frame") (word "key_index") (word "clock") key,
    memory 3 (word "frame") (word "height_next") (word "clock") next,
    memory 5 (word "code") codeIndex (word "clock") codeWords,
    StorageContext.history (word "clock"),
    StorageContext.kvHistory 11 key (word "clock") next,
    StorageContext.kvHistory 13 key (word "clock") warmAfter]
  if changed then
    instructions := instructions ++ #[
      instruction "storage_original_difference" "Previous transaction-original timestamp is strictly earlier"
        (.sub64 (word "storage_original_time") (word "clock") (some true)),
      instruction "storage_refund_difference" "Previous refund-field timestamp is strictly earlier"
        (.sub64 (word "storage_refund_time") (word "clock") (some true)),
      instruction "storage_refund_next" "Signed frame refund update with a discarded unsigned carry"
        (.add64 (word "storage_refund") (word "storage_refund_delta") none),
      instruction "refund_old_sign" "Sign bit of the previous frame refund"
        (.slice (word "storage_refund") 63 1),
      instruction "refund_delta_sign" "Sign bit of the exact refund delta"
        (.slice (word "storage_refund_delta") 63 1),
      instruction "refund_next_sign" "Sign bit of the updated frame refund"
        (.slice (word "storage_refund_next") 63 1)]
    assertions := assertions ++ #[.range price 32,
      .fieldMul (((literal 1).xor (word "refund_old_sign")).xor (word "refund_delta_sign"))
        ((word "refund_next_sign").xor (word "refund_old_sign")) (literal 0)]
    receives := receives ++ #[
      StorageContext.kvHistory 15 key (word "storage_original_time") original,
      memory 4 (word "frame") (literal 0x103) (word "storage_refund_time")
        ⟨word "storage_refund",literal 0,literal 0,literal 0⟩]
    sends := sends ++ #[
      StorageContext.kvHistory 15 key (word "clock") original,
      memory 4 (word "frame") (literal 0x103) (word "clock")
        ⟨word "storage_refund_next",literal 0,literal 0,literal 0⟩]
  if cold || changed then
    inputs := inputs ++ #[named "journal_top" "Owned next undo-record index",
      named "journal_frontier" "Previous journal-head frontier"]
    instructions := instructions.push (instruction "journal_frontier_difference"
      "Owned head frontier is no later than this opcode"
      (.sub64 (word "clock") (word "journal_frontier") (some false)))
    let mut entries : Array (Nat × Expr × String × Word256) := #[]
    let mut nextTop := word "journal_top"
    if cold then
      instructions := instructions.push (instruction "journal_after_warm"
        "Owned head after journaling the cold-to-warm transition"
        (.add64 nextTop (literal 1) (some false)))
      entries := entries.push (13,nextTop,"journal_warm_time",Word256.zero)
      nextTop := word "journal_after_warm"
    if changed then
      instructions := instructions.push (instruction "journal_after_store"
        "Owned head after journaling the changed persistent value"
        (.add64 nextTop (literal 1) (some false)))
      entries := entries.push (11,nextTop,"journal_store_time",current)
      nextTop := word "journal_after_store"
    receives := receives.push (JournalProtocol.head (word "run") (word "journal_frontier") (word "journal_top"))
    sends := sends.push (JournalProtocol.head (word "run") (word "clock") nextTop)
    for (kind,index,timeName,previous) in entries do
      inputs := inputs.push (named timeName "Common previous timestamp of this zero journal triple")
      instructions := instructions.push (instruction s!"{timeName}_difference"
        "The zero journal triple precedes the current opcode clock"
        (.sub64 (word timeName) (word "clock") (some true)))
      receives := receives ++ JournalProtocol.triple (word "run") index (word timeName)
        Word256.zero Word256.zero Word256.zero
      sends := sends ++ JournalProtocol.triple (word "run") index (word "clock")
        (JournalProtocol.header StorageContext.owner (literal kind) StorageContext.generation) key previous
  return {
    name := s!"opcode_SSTORE_0x55_{if cold then "cold" else "warm"}_{if changed then "changed" else "unchanged"}"
    inputs, instructions, assertions, receives, sends
    outputs := #[]
    calls := if changed then #[⟨"sstore_pricing",original.toArray ++ current.toArray ++ next.toArray ++
      #[literal (if cold then 0 else 1)],#[price,word "storage_refund_delta",literal 0]⟩] else #[] }

def components : Array Source :=
  #[StoragePricing.source,opcode false false,opcode true false,opcode false true,opcode true true]

end ZkEvm.WordDsl.PersistentStore
