import ZkEvm.WordDsl.JournalProtocol

/-! Authorized journal initialization and finalization. A single root
channel-108 authorization creates one owned head and the exact channel-24
declaration demand. Channel 23 batches grouped indices, not independent
namespace cells. Every final header/key/previous triple has one timestamp.
Root run freshness and the writer head/triple invariants remain explicit
protocol obligations; arbitrary per-key promises do not establish them.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.JournalDeclarations
open StackStep

def demand (run capacity finalClock : Expr) : Array Expr :=
  #[literal 24, run, capacity, finalClock]

def cursor (run nextKey capacity finalClock : Expr) : Array Expr :=
  #[literal 23, run, nextKey, capacity, finalClock]

/-- One authorized token per fresh run, supplied by root admission. The
final clock bounds both final cell timestamps and the final head frontier.
-/
def headBoundary (run initialFrontier finalFrontier finalTop capacity finalClock : Expr) : Array Expr :=
  #[literal 108, run, initialFrontier, finalFrontier, finalTop, capacity, finalClock]

def headAnchor : Source := {
  name := "declare_journal_head_anchor"
  inputs := #[named "run" "Fresh journal owner/run identifier",
    named "initial_frontier" "Authorized earliest first head observation",
    named "final_frontier" "Actual final owned-head frontier",
    named "final_top" "Actual final owned-head logical top",
    named "capacity" "Exclusive capacity of journal indices",
    named "final_clock" "Authorized bound on final cell times and final head frontier"]
  instructions := #[
    instruction "frontier_order_difference" "The final frontier cannot precede the initial frontier"
      (.sub64 (word "final_frontier") (word "initial_frontier") (some false)),
    instruction "frontier_limit_difference" "The final clock also bounds the final head frontier"
      (.sub64 (word "final_clock") (word "final_frontier") (some false)),
    instruction "top_limit_difference" "The final logical top does not exceed journal capacity"
      (.sub64 (word "capacity") (word "final_top") (some false))]
  assertions := #[], outputs := #[]
  receives := #[headBoundary (word "run") (word "initial_frontier") (word "final_frontier")
    (word "final_top") (word "capacity") (word "final_clock"),
    JournalProtocol.head (word "run") (word "final_frontier") (word "final_top")]
  sends := #[JournalProtocol.head (word "run") (word "initial_frontier") (literal 0),
    demand (word "run") (word "capacity") (word "final_clock")] }

def rowAnchor : Source := {
  name := "declare_journal_anchor"
  inputs := #[named "run" "Journal owner/run identifier", named "final_cursor" "Cursor after the final declared index",
    named "capacity" "Exclusive authorized journal capacity", named "final_clock" "Authorized final timestamp bound"]
  instructions := #[], assertions := #[], outputs := #[]
  receives := #[demand (word "run") (word "capacity") (word "final_clock"),
    cursor (word "run") (word "final_cursor") (word "capacity") (word "final_clock")]
  sends := #[cursor (word "run") (literal 0) (word "capacity") (word "final_clock")] }

private def key (row : Nat) : Expr := word s!"key_{row}"
private def stamp (row : Nat) : Expr := word s!"final_time_{row}"
private def value (registerPrefix : String) (row : Nat) : Word256 := Word256.ofPrefix s!"{registerPrefix}_{row}"

/-- One row is one trail index and three full EVM words. Its common final
timestamp is explicit in all three endpoint tuples. Sorted keys forbid
duplicate initialization; row groups never split header/key/value cells.
-/
def batch (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Journal declaration batch must have one or sixteen indices"
  let mut inputs := #[named "run" "Journal owner/run identifier", named "cursor" "Smallest allowed next index",
    named "capacity" "Exclusive authorized journal capacity", named "final_clock" "Authorized final timestamp bound"]
  let mut instructions := #[]
  let mut receives := #[cursor (word "run") (word "cursor") (word "capacity") (word "final_clock")]
  let mut sends := #[cursor (word "run") (word "next_cursor") (word "capacity") (word "final_clock")]
  for row in [:count] do
    inputs := inputs ++ #[named s!"key_{row}" s!"Declared journal index {row}",
      named s!"final_time_{row}" s!"One actual final timestamp shared by all three cells at row {row}"] ++
      limbInputs s!"final_header_{row}" s!"Final header at row {row}" ++
      limbInputs s!"final_key_{row}" s!"Final saved KV key at row {row}" ++
      limbInputs s!"final_previous_{row}" s!"Final saved previous KV value at row {row}"
    instructions := instructions ++ #[
      instruction s!"key_order_difference_{row}"
        (if row = 0 then "First key is at least the incoming cursor" else "Declared keys strictly increase")
        (if row = 0 then .sub64 (key row) (word "cursor") (some false)
         else .sub64 (key (row - 1)) (key row) (some true)),
      instruction s!"key_limit_difference_{row}" "The complete index is below the exclusive capacity"
        (.sub64 (key row) (word "capacity") (some true)),
      instruction s!"final_time_difference_{row}" "The actual common timestamp is at most the authorized final clock"
        (.sub64 (word "final_clock") (stamp row) (some false))]
    sends := sends ++ JournalProtocol.triple (word "run") (key row) (literal 0)
      Word256.zero Word256.zero Word256.zero
    receives := receives ++ JournalProtocol.triple (word "run") (key row) (stamp row)
      (value "final_header" row) (value "final_key" row) (value "final_previous" row)
  instructions := instructions.push (instruction "next_cursor" "Last declared index plus one, without overflow"
    (.add64 (key (count - 1)) (literal 1) (some false)))
  return {
    name := s!"declare_journal_{count}", inputs, instructions, assertions := #[], outputs := #[], receives, sends }

def components : Except String (Array Source) := do
  return #[headAnchor, rowAnchor, ← batch 1, ← batch 16]

end ZkEvm.WordDsl.JournalDeclarations
