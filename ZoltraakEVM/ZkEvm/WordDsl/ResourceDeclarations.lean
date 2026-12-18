import ZkEvm.WordDsl.StackStep

/-! Sparse zero-initialized scratch histories, with one owned cursor channel.
The anchor admits RAM, stack, cold-frame and log-metadata namespaces only.
Declaration batches have one or sixteen keys, independent of namespace.
Each batch supplies initial zero cells and consumes their final histories.
No memory read or write is an execution component in this module.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.ResourceDeclarations
open StackStep

/-- Channel 107 is separate from immutable-node declaration channel 4. -/
def cursor (nextKey : Expr) : Array Expr :=
  #[literal 107, word "namespace", word "run", word "owner", nextKey,
    word "word_limit", word "final_clock"]

private def commonInputs : Array NamedWord :=
  #[named "run" "Execution identifier",
    named "owner" "Scratch resource-owner identifier",
    named "cursor" "Smallest key this batch may declare; preceding key plus one",
    named "word_limit" "Exclusive bound on declared resource keys",
    named "final_clock" "Upper bound on final cell timestamps",
    named "namespace" "RAM 0, stack 3, cold frame 4 or log metadata 21"]

/-- This finite-set polynomial has exactly the four allowed namespace roots
in F64. It needs two result words, with its final product constrained to zero.
-/
def anchor : Source := {
  name := "declare_scratch_anchor"
  inputs := commonInputs.set! 2 (named "final_cursor" "Cursor reached after the final declaration batch")
  instructions := #[
    instruction "namespace_product_0_3" "First namespace admission factor"
      (.fieldMul (word "namespace") ((word "namespace").xor (literal 3))),
    instruction "namespace_product_4_21" "Second namespace admission factor"
      (.fieldMul ((word "namespace").xor (literal 4))
        ((word "namespace").xor (literal 21)))]
  assertions := #[.fieldMul (word "namespace_product_0_3")
    (word "namespace_product_4_21") (literal 0)]
  outputs := #[]
  receives := #[
    #[literal 5, word "namespace", word "run", word "owner",
      word "word_limit", word "final_clock"],
    cursor (word "final_cursor")]
  sends := #[cursor (literal 0)] }

private def key (row : Nat) : Expr := word s!"key_{row}"
private def stamp (row : Nat) : Expr := word s!"final_time_{row}"
private def value (row : Nat) : Word256 := Word256.ofPrefix s!"final_value_{row}"

/-- First key ≥ incoming cursor, subsequent keys strictly increase, every key
is below word_limit, and each final timestamp is at most final_clock. The
outgoing cursor is last key plus one, with integer overflow prohibited.
-/
def batch (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Scratch declaration batch must have one or sixteen keys"
  let mut inputs := commonInputs
  let mut instructions := #[]
  let mut receives := #[cursor (word "cursor")]
  let mut sends := #[cursor (word "next_cursor")]
  for row in [:count] do
    inputs := inputs ++ #[
      named s!"key_{row}" s!"Declared resource key {row}",
      named s!"final_time_{row}" s!"Final timestamp of resource key {row}"] ++
      limbInputs s!"final_value_{row}" s!"Final value of resource key {row}"
    instructions := instructions.push (instruction s!"key_order_difference_{row}"
      (if row = 0 then "Require first key at least incoming cursor"
        else "Require preceding key strictly below this key")
      (if row = 0 then .sub64 (key row) (word "cursor") (some false)
        else .sub64 (key (row - 1)) (key row) (some true)))
    instructions := instructions.push (instruction s!"key_limit_difference_{row}"
      "Require key strictly below the exclusive resource limit"
      (.sub64 (key row) (word "word_limit") (some true)))
    instructions := instructions.push (instruction s!"final_time_difference_{row}"
      "Require final cell timestamp at most the declared final clock"
      (.sub64 (word "final_clock") (stamp row) (some false)))
    -- Namespace is a dynamic, authenticated resource word, so spell out the
    -- tuple instead of using StackStep.memory's public-Nat namespace helper.
    sends := sends.push (#[literal 1, word "namespace", word "owner", key row, literal 0] ++ Word256.zero.toArray)
    receives := receives.push (#[literal 1, word "namespace", word "owner", key row, stamp row] ++ (value row).toArray)
  instructions := instructions.push (instruction "next_cursor"
    "Last declared key plus one, with no integer overflow"
    (.add64 (key (count - 1)) (literal 1) (some false)))
  return {
    name := s!"declare_scratch_{count}"
    inputs, instructions
    assertions := #[], outputs := #[]
    receives, sends }

def components : Except String (Array Source) := do
  return #[anchor, ← batch 1, ← batch 16]

end ZkEvm.WordDsl.ResourceDeclarations
