import ZkEvm.WordDsl.StackStep

/-! Typed namespace-2 input histories, authenticated by exact public
input-word facts. One/sixteen-row batches reuse each four-limb value at
both history endpoints. Root admission supplies globally fresh namespace-2
owners across all runs and the canonical byte-view metadata. Only valid
readonly namespace-2 clients may execute between those endpoints.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.ImmutableInputDeclarations
open StackStep

def fact (run owner index : Expr) (data : Word256) : Array Expr :=
  #[literal 101, literal 2, run, owner, index] ++ data.toArray

def demand (run owner wordLimit finalClock : Expr) : Array Expr :=
  #[literal 110, run, owner, wordLimit, finalClock]

def cursor (run owner nextKey wordLimit finalClock : Expr) : Array Expr :=
  #[literal 109, run, owner, nextKey, wordLimit, finalClock]

private def history (owner index timestamp : Expr) (data : Word256) : Array Expr :=
  memory 2 owner index timestamp data

def anchor : Source := {
  name := "declare_immutable_input_anchor"
  inputs := #[named "run" "Input fact run identifier", named "input_owner" "Globally fresh namespace-2 owner",
    named "final_cursor" "Cursor after the final input cell declaration",
    named "word_limit" "Exclusive physical cell limit derived from the admitted byte image",
    named "final_clock" "Authorized upper bound on final readonly history timestamps"]
  instructions := #[instruction "word_limit_difference" "A 64-bit byte address has at most 2^59 physical cells"
    (.sub64 (literal (2 ^ 59)) (word "word_limit") (some false))]
  assertions := #[], outputs := #[]
  receives := #[demand (word "run") (word "input_owner") (word "word_limit") (word "final_clock"),
    cursor (word "run") (word "input_owner") (word "final_cursor") (word "word_limit") (word "final_clock")]
  sends := #[cursor (word "run") (word "input_owner") (literal 0) (word "word_limit") (word "final_clock")] }

private def key (row : Nat) : Expr := word s!"key_{row}"
private def stamp (row : Nat) : Expr := word s!"final_time_{row}"
private def data (row : Nat) : Word256 := Word256.ofPrefix s!"data_{row}"

def batch (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Immutable input declaration batch must have one or sixteen cells"
  let mut inputs := #[named "run" "Input fact run identifier", named "input_owner" "Globally fresh namespace-2 owner",
    named "cursor" "Smallest key this batch may declare", named "word_limit" "Exclusive authorized physical cell limit",
    named "final_clock" "Authorized final history timestamp bound"]
  let mut instructions := #[]
  let mut assertions := #[]
  let mut receives := #[cursor (word "run") (word "input_owner") (word "cursor") (word "word_limit") (word "final_clock")]
  let mut sends := #[cursor (word "run") (word "input_owner") (word "next_cursor") (word "word_limit") (word "final_clock")]
  for row in [:count] do
    inputs := inputs ++ #[named s!"key_{row}" s!"Declared physical input cell index {row}",
      named s!"final_time_{row}" s!"Actual final readonly timestamp at row {row}"] ++
      limbInputs s!"data_{row}" s!"Exact admitted padded input word at row {row}"
    instructions := instructions ++ #[
      instruction s!"key_order_difference_{row}"
        (if row = 0 then "First key is at least the incoming cursor" else "Declared physical keys strictly increase")
        (if row = 0 then .sub64 (key row) (word "cursor") (some false)
         else .sub64 (key (row - 1)) (key row) (some true)),
      instruction s!"key_limit_difference_{row}" "Input key is below the authorized physical limit"
        (.sub64 (key row) (word "word_limit") (some true)),
      instruction s!"final_time_difference_{row}" "Final readonly timestamp is at most the final clock"
        (.sub64 (word "final_clock") (stamp row) (some false))]
    assertions := assertions.push (.range (key row) 59)
    receives := receives ++ #[fact (word "run") (word "input_owner") (key row) (data row),
      history (word "input_owner") (key row) (stamp row) (data row)]
    sends := sends.push (history (word "input_owner") (key row) (literal 0) (data row))
  instructions := instructions.push (instruction "next_cursor" "Last physical cell index plus one, without overflow"
    (.add64 (key (count - 1)) (literal 1) (some false)))
  return {
    name := s!"declare_immutable_input_{count}", inputs, instructions, assertions, outputs := #[], receives, sends }

def components : Except String (Array Source) := do
  return #[anchor, ← batch 1, ← batch 16]

end ZkEvm.WordDsl.ImmutableInputDeclarations
