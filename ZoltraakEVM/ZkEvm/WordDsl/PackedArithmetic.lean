import ZkEvm.WordDsl

/-! Direct word-DSL source for packed optimistic binary stack operations.
The input and result names are the register/port layout documentation. This
does not import or recognize the old BVExpr or Boolean circuit descriptors.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.PackedArithmetic

private def word := Expr.word
private def literal := Expr.literal
private def named (name role : String) : NamedWord := ⟨name, role⟩
private def words (registerPrefix : String) : Array Expr :=
  (Array.range 4).map fun index => word s!"{registerPrefix}_{index}"
private def limbs (registerPrefix role : String) : Array NamedWord :=
  (Array.range 4).map fun index => named s!"{registerPrefix}_{index}" s!"{role}, little-endian limb {index}"
private def instruction (name role : String) (operation : Operation) : Instruction :=
  ⟨#[named name role], operation⟩

private def memory (space : Nat) (owner index timestamp : Expr) (values : Array Expr) : Array Expr :=
  #[literal 1, literal space, owner, index, timestamp] ++ values

private def control (dispatch clock pc hot : Expr) : Array Expr :=
  #[literal 2, dispatch, word "run", clock, word "frame", word "code", pc, hot, word "code_size"]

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
  | .add => #[⟨limbs "arithmetic_result" "Modular arithmetic result",
      .addChain (words "stack_top") (words "stack_lower") false⟩]
  | .sub => #[⟨limbs "arithmetic_result" "Modular arithmetic result",
      .addChain (words "stack_top") (words "stack_lower") true⟩]
  | .bitAnd | .bitOr => (Array.range 4).map fun index =>
      instruction s!"overlap_{index}" s!"Bitwise conjunction of input limb {index}"
        (.and64 (word s!"stack_top_{index}") (word s!"stack_lower_{index}"))
  | .bitXor => #[]

/-- XOR and the final OR value are affine expressions, not extra carriers. -/
private def resultLimbs (operation : BinaryOperation) : Array Expr :=
  match operation with
  | .add | .sub => words "arithmetic_result"
  | .bitAnd => words "overlap"
  | .bitOr => (Array.range 4).map fun index =>
      ((word s!"stack_top_{index}").xor (word s!"stack_lower_{index}")).xor (word s!"overlap_{index}")
  | .bitXor => (Array.range 4).map fun index =>
      (word s!"stack_top_{index}").xor (word s!"stack_lower_{index}")

/-- One shared source constructor for the successful gas-three binary family. -/
def source (operation : BinaryOperation) : Source := Id.run do
  let opcode := operation.opcode
  let result := resultLimbs operation
  let hotCharge := 3 + 2 ^ 32
  let inputs := #[
    named "run" "Execution identifier",
    named "frame" "Current stack/RAM resource owner",
    named "code" "Current immutable code resource owner",
    named "clock" "Current opcode timestamp",
    named "pc" "Current byte program counter",
    named "hot" "Packed remaining gas (32 bits), stack height (11 bits), paid memory extent (21 bits)",
    named "code_size" "Code size from the hot execution record"] ++
    limbs "code_word" "Current 32-byte code block" ++
    limbs "stack_top" "Top EVM stack word" ++
    limbs "stack_lower" "Second EVM stack word" ++ #[
      named "top_time" "Previous timestamp of the top stack cell",
      named "lower_time" "Previous timestamp of the second stack cell",
      named "code_time" "Previous timestamp of the code cell"]
  let instructions := operationInstructions operation ++ #[
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Sequential successor byte address; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Charged gas and decremented height in the same carrier"
      (.sub64 (word "hot") (literal hotCharge) (some false)),
    instruction "height_one" "Old height minus one: top-cell index and successor height"
      (.slice (word "hot_next") 32 11),
    instruction "height_two" "Old height minus two: second-cell/result index"
      (.sub64 (word "height_one") (literal 1) (some false)),
    instruction "pc_low" "Byte position inside the current 32-byte code block"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Fetched opcode byte; CodeByte checks its five-bit index"
      (.codeByte (words "code_word") ((word "pc_low").xor (literal 31))),
    instruction "top_difference" "Strict top-cell timestamp subtraction"
      (.sub64 (word "top_time") (word "clock") (some true)),
    instruction "lower_difference" "Strict second-cell timestamp subtraction"
      (.sub64 (word "lower_time") (word "clock") (some true)),
    instruction "code_difference" "Strict code-cell timestamp subtraction"
      (.sub64 (word "code_time") (word "clock") (some true))]
  let carryWord := ((word "hot").xor (literal (Nat.xor (2 ^ 64 - 1) hotCharge))).xor (word "hot_next")
  let carryTaps := 2 ^ 32 + 2 ^ 43
  let assertions := #[
    Assertion.and64 carryWord (literal carryTaps) (literal carryTaps),
    Assertion.range (word "height_one") 10]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let receives := #[
    control (literal opcode) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "height_one") (word "top_time") (words "stack_top"),
    memory 3 (word "frame") (word "height_two") (word "lower_time") (words "stack_lower"),
    memory 5 (word "code") codeIndex (word "code_time") (words "code_word")]
  let sends := #[
    control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
    memory 3 (word "frame") (word "height_one") (word "clock") (words "stack_top"),
    memory 3 (word "frame") (word "height_two") (word "clock") result,
    memory 5 (word "code") codeIndex (word "clock") (words "code_word")]
  return {
    name := operation.componentName
    inputs, instructions, assertions, sends, receives
    outputs := result.mapIdx fun index value =>
      ⟨s!"result_limb_{index}", "EVM binary-operation result, little-endian", value⟩ }

def components : Array Source :=
  #[source .add, source .sub, source .bitAnd, source .bitOr, source .bitXor]

end ZkEvm.WordDsl.PackedArithmetic
