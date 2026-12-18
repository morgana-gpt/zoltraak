import ZkEvm.WordDsl.StackStep

/-! Direct packed ADD/SUB/AND/OR/XOR bodies. Arithmetic is declared here;
stack/control/history bookkeeping is shared by the public StackStep API.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.PackedArithmetic
open StackStep

/-- The operation is a public source choice, with common stack and control ports. -/
inductive BinaryOperation where
  | add | sub | bitAnd | bitOr | bitXor

def BinaryOperation.opcode : BinaryOperation → Nat
  | .add => 0x01 | .sub => 0x03 | .bitAnd => 0x16 | .bitOr => 0x17 | .bitXor => 0x18

def BinaryOperation.componentName : BinaryOperation → String
  | .add => "opcode_ADD_0x01_variant_1"
  | .sub => "opcode_SUB_0x03_variant_1"
  | .bitAnd => "opcode_AND_0x16_variant_1"
  | .bitOr => "opcode_OR_0x17_variant_1"
  | .bitXor => "opcode_XOR_0x18_variant_1"

private def operationInstructions : BinaryOperation → Array Instruction
  | .add => #[⟨limbInputs "arithmetic_result" "Modular arithmetic result",
      .addChain (Word256.ofPrefix "stack_top").toArray (Word256.ofPrefix "stack_lower").toArray false⟩]
  | .sub => #[⟨limbInputs "arithmetic_result" "Modular arithmetic result",
      .addChain (Word256.ofPrefix "stack_top").toArray (Word256.ofPrefix "stack_lower").toArray true⟩]
  | .bitAnd | .bitOr => (Array.range 4).map fun index =>
      instruction s!"overlap_{index}" s!"Bitwise conjunction of input limb {index}"
        (.and64 (word s!"stack_top_{index}") (word s!"stack_lower_{index}"))
  | .bitXor => #[]

/-- XOR and the final OR value remain affine views, without output carriers. -/
private def resultWord (operation : BinaryOperation) : Word256 :=
  match operation with
  | .add | .sub => Word256.ofPrefix "arithmetic_result"
  | .bitAnd => Word256.ofPrefix "overlap"
  | .bitOr => ((Word256.ofPrefix "stack_top").zipWith (Word256.ofPrefix "stack_lower") Expr.xor)
      |>.zipWith (Word256.ofPrefix "overlap") Expr.xor
  | .bitXor => (Word256.ofPrefix "stack_top").zipWith (Word256.ofPrefix "stack_lower") Expr.xor

def source (operation : BinaryOperation) : Source :=
  StackStep.binary operation.componentName (literal operation.opcode) (literal 3) {
    instructions := operationInstructions operation
    result := resultWord operation }

def components : Array Source :=
  #[source .add, source .sub, source .bitAnd, source .bitOr, source .bitXor]

end ZkEvm.WordDsl.PackedArithmetic
