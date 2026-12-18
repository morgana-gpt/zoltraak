import ZkEvm.WordDsl.PackedArithmetic

/-! AND uses four word conjunctions. OR adds affine XOR views to those
conjunctions. XOR and NOT are entirely affine views of the stack inputs.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Bitwise
open StackStep

def bitNot : Source :=
  StackStep.unary "opcode_NOT_0x19_variant_1" (literal 0x19) (literal 3) {
    result := (Word256.ofPrefix "stack_top").map (fun value => value.xor (literal (2 ^ 64 - 1))) }

def components : Array Source :=
  #[PackedArithmetic.source .bitAnd, PackedArithmetic.source .bitOr,
    PackedArithmetic.source .bitXor, bitNot]

end ZkEvm.WordDsl.Bitwise
