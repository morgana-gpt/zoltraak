import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.JournalProtocol

/-! Journal rollback restores one KV word and clears its three journal
cells at the same current timestamp. The header packs the 160-bit KV owner
in its first 160 bits, the undo kind in the next 32 bits and generation in
the last 64 bits. The rollback cursor owns the trail until its top reaches
the saved mark; only rollback completion returns that ownership. Journal
header/key/saved-value cells have a common-time producer/consumer ABI:
initial declaration and every append or rollback writer must visit the
triple together at one timestamp. The generic resource provider only binds
per-key final promises; it does not establish this producer obligation.
Every consumer history tuple binds the same word, without a mixed-time
fallback. Append producers must use the same triple contract.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Journal
open StackStep JournalProtocol

private def prefixInputs : Array NamedWord := #[
  named "run" "Execution owning the rollback journal",
  named "clock" "Current rollback timestamp",
  named "trail_top" "Journal head before restoring the most recent entry",
  named "mark" "Saved journal head at which rollback stops",
  named "rollback_frame" "Frame waiting for rollback completion"]

def restoreWord : Except String Source := do
  let lookup ← OpcodeSet.fragment "undo_kind" (word "kind") #[11,12,13,14,16,17,22]
  let owner : Owner160 := ⟨word "journal_header_0",word "journal_header_1",word "owner_high"⟩
  let key := Word256.ofPrefix "journal_key"
  let previous := Word256.ofPrefix "previous_value"
  return {
    name := "revert_word"
    inputs := prefixInputs ++ #[
      named "journal_header_0" "KV owner low 64 bits",
      named "journal_header_1" "KV owner middle 64 bits",
      named "journal_header_2" "KV owner high 32 bits below the 32-bit undo kind",
      named "journal_header_3" "KV generation identifier"] ++
      limbInputs "journal_key" "Journaled KV key" ++
      limbInputs "previous_value" "KV value saved before the reverted write" ++
      limbInputs "current_value" "Current KV value being restored" ++ #[
        named "journal_time" "Common previous timestamp of the header/key/saved-value triple",
        named "current_time" "Previous current-KV timestamp"]
    instructions := #[
      instruction "owner_high" "Checked high 32 bits of the 160-bit KV owner"
        (.slice (word "journal_header_2") 0 32),
      instruction "kind" "Checked 32-bit undo kind from the packed header"
        (.slice (word "journal_header_2") 32 32)] ++ lookup.instructions ++ #[
      instruction "entry_index" "Last journal entry; empty head is forbidden"
        (.sub64 (word "trail_top") (literal 1) (some false)),
      instruction "mark_difference" "Restored entry is at or above the saved mark"
        (.sub64 (word "entry_index") (word "mark") (some false)),
      instruction "clock_next" "Next rollback timestamp; overflow forbidden"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "journal_difference" "The common journal-triple timestamp is strictly earlier"
        (.sub64 (word "journal_time") (word "clock") (some true)),
      instruction "current_difference" "Current-KV timestamp is strictly earlier"
        (.sub64 (word "current_time") (word "clock") (some true))]
    assertions := lookup.assertions
    outputs := #[]
    receives := #[
      cursor (word "run") (word "clock") (word "trail_top") (word "mark") (word "rollback_frame")] ++
      triple (word "run") (word "entry_index") (word "journal_time")
        (Word256.ofPrefix "journal_header") key previous ++ #[
      kvRecord (word "kind") owner (word "journal_header_3") key (word "current_time") (Word256.ofPrefix "current_value")]
    sends := #[
      cursor (word "run") (word "clock_next") (word "entry_index") (word "mark") (word "rollback_frame")] ++
      triple (word "run") (word "entry_index") (word "clock") Word256.zero Word256.zero Word256.zero ++ #[
      kvRecord (word "kind") owner (word "journal_header_3") key (word "clock") previous] }

def done : Source := {
  name := "revert_done"
  inputs := prefixInputs
  instructions := #[]
  assertions := #[.equal (word "trail_top") (word "mark")]
  outputs := #[]
  receives := #[cursor (word "run") (word "clock") (word "trail_top") (word "mark") (word "rollback_frame")]
  sends := #[completion (word "run") (word "rollback_frame") (word "clock") (word "trail_top")] }

def components : Except String (Array Source) := do return #[← restoreWord,done]

end ZkEvm.WordDsl.Journal
