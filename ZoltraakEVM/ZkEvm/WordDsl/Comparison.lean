import ZkEvm.WordDsl.StackStep

/-! Direct unsigned/signed comparisons, EQ and ISZERO.

The comparison operation lowers to four word subtractions with derived carry
links and one field Boolean constraint. XOR of the most significant bit maps
two's-complement order to unsigned order, without a sign-selection circuit.
Zero reduction uses three word conjunctions for OR views, then two field
products for a zero test. Every returned flag is the full word 0 or 1.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Comparison
open StackStep

private def flagWord : Word256 := ⟨word "comparison_flag", literal 0, literal 0, literal 0⟩

private def zeroBody (value : Word256) : Body := Id.run do
  let low := (value.limb0.xor value.limb1).xor (word "overlap_low")
  let high := (value.limb2.xor value.limb3).xor (word "overlap_high")
  return {
    instructions := #[
      instruction "overlap_low" "Conjunction of the low pair for exact OR reduction"
        (.and64 value.limb0 value.limb1),
      instruction "overlap_high" "Conjunction of the high pair for exact OR reduction"
        (.and64 value.limb2 value.limb3),
      instruction "overlap_pairs" "Conjunction of the two pairwise OR views" (.and64 low high),
      instruction "comparison_flag" "Canonical flag: all four limbs are zero"
        (.isZero64 ((low.xor high).xor (word "overlap_pairs")))]
    result := flagWord }

private def signedBias (value : Word256) : Word256 :=
  { value with limb3 := value.limb3.xor (literal (2 ^ 63)) }

private def lessBody (reverse signed : Bool) : Body := Id.run do
  let top := Word256.ofPrefix "stack_top"
  let lower := Word256.ofPrefix "stack_lower"
  let first := if reverse then lower else top
  let second := if reverse then top else lower
  let first := if signed then signedBias first else first
  let second := if signed then signedBias second else second
  return {
    instructions := #[instruction "comparison_flag" "Canonical unsigned borrow flag"
      (.lessThan first.toArray second.toArray)]
    result := flagWord }

def lessThan : Source :=
  binary "opcode_LT_0x10_variant_1" (literal 0x10) (literal 3) (lessBody false false)
def greaterThan : Source :=
  binary "opcode_GT_0x11_variant_1" (literal 0x11) (literal 3) (lessBody true false)
def signedLessThan : Source :=
  binary "opcode_SLT_0x12_variant_1" (literal 0x12) (literal 3) (lessBody false true)
def signedGreaterThan : Source :=
  binary "opcode_SGT_0x13_variant_1" (literal 0x13) (literal 3) (lessBody true true)
def equal : Source :=
  binary "opcode_EQ_0x14_variant_1" (literal 0x14) (literal 3)
    (zeroBody ((Word256.ofPrefix "stack_top").zipWith (Word256.ofPrefix "stack_lower") Expr.xor))
def isZero : Source :=
  unary "opcode_ISZERO_0x15_variant_1" (literal 0x15) (literal 3)
    (zeroBody (Word256.ofPrefix "stack_top"))

def components : Array Source :=
  #[lessThan, greaterThan, signedLessThan, signedGreaterThan, equal, isZero]

end ZkEvm.WordDsl.Comparison
