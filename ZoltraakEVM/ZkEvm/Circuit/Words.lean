import ZkEvm.Circuit.Memory

/-! Word comparisons, byte selection and sign extension are finite
circuits. Byte and sign-extension indices split into below 32 and
at least 32, so their shifts use five index bits. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def wordNonzero (value : BVExpr 256) : BVExpr 1 :=
  .extract 255 1 (.bin value .or (sub (.const 0) value))

def wordLess (left right : BVExpr 256) : BVExpr 256 :=
  zeroExtend (.extract 256 1 (sub (zeroExtend left 1) (zeroExtend right 1))) 255

def comparison (opcode : Nat) (left right : BVExpr 256) : BVExpr 256 :=
  match opcode with
  | 0x10 => wordLess left right
  | 0x11 => wordLess right left
  | 0x12 => wordLess (.bin left .xor (.const (2^255))) (.bin right .xor (.const (2^255)))
  | 0x13 => wordLess (.bin right .xor (.const (2^255))) (.bin left .xor (.const (2^255)))
  | _ => zeroExtend (.un .not (wordNonzero (.bin left .xor right))) 255

def indexedByte (opcode : Nat) (index value : BVExpr 256) : BVExpr 256 :=
  let low : BVExpr 5 := .extract 0 5 index
  let shift : BVExpr 8 := .append (sub (.const 31) low) (.const (0 : BitVec 3)) rfl
  if opcode = 0x1a then zeroExtend (.extract 0 8 (.shiftRight value shift)) 248
  else .arithShiftRight (.shiftLeft value shift) shift

/-- Variables 0–7 are control, 8 the instruction word, 9 the stack
word, 10–11 their old timestamps and 12 the guessed destination. -/
def unaryStep (opcode : Nat) (operation : BVExpr 256) (cost : Nat := 3) :
    Except String NamedCircuit := do
  let instruction : BVExpr 256 := .var 8
  let shift := BVExpr.shiftLeft
    (sub (scalarConstant 31) (.bin (scalarInput 4) .and (scalarConstant 31))) (.const (3 : BitVec 8))
  let fetched : BVExpr 64 := zeroExtend
    (.extract 0 8 (.shiftRight instruction (.extract 0 8 shift))) 56
  let ordinary := wordLimbs operation ++ [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    sub (scalarInput 5) (scalarConstant cost), sub (scalarInput 6) (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched]
  let guards := [
    borrow (scalarInput 5) (scalarConstant cost),
    borrow (scalarInput 6) (scalarConstant 1), borrow (scalarConstant 1024) (scalarInput 6),
    borrow (scalarInput 7) (scalarConstant 1),
    borrow (sub (scalarInput 7) (scalarConstant 1)) (scalarInput 4),
    carry (scalarInput 3), carry (scalarInput 4), borrow (scalarInput 3) (scalarConstant 1),
    borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 10),
    borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 11),
    .bin fetched .xor (.bin (scalarInput 12) .and (scalarConstant 255)),
    .shiftRight (scalarInput 12) (.const (16 : BitVec 8))]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,64,64,64] expr
  let stackWord := laneInputs 12 4
  let codeWord := laneInputs 8 4
  return {
    name := s!"opcode_{opcode}_variant_1"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (constantWord (256 + opcode)) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6),
      memory 3 (inputWord 1) (outputWord 7) (inputWord 16) stackWord,
      memory 1 (inputWord 2) (outputWord 8) (inputWord 17) codeWord]
    sends := #[
      control (inputWord 18) (outputWord 4) (outputWord 5) (outputWord 6) (inputWord 6),
      memory 3 (inputWord 1) (outputWord 7) (inputWord 3) (laneOutputs 0 4),
      memory 1 (inputWord 2) (outputWord 8) (inputWord 3) codeWord] }

def wordComponents : Except String (Array NamedCircuit) := do
  let mut result ← memoryComponents
  for opcode in [0x10,0x11,0x12,0x13,0x14] do
    result := result.push (← named s!"word_compare_{opcode}" #[256,256]
      (comparison opcode (.var 0) (.var 1)))
    result := result.push (← binaryStep opcode (comparison opcode (.var 9) (.var 10)))
  for opcode in [0x0b,0x1a] do
    let low ← named s!"word_index_low_{opcode}" #[256,256]
      (indexedByte opcode (.var 0) (.var 1))
    result := result.push { low with zeroInputs := (Array.range 251).map (· + 5) }
    let worker ← binaryStep opcode (indexedByte opcode (.var 9) (.var 10))
      (cost := if opcode = 0x0b then 5 else 3)
    result := result.push { worker with zeroInputs := (Array.range 251).map (· + 768 + 5) }
    let index : BVExpr 256 := .var 9
    let upper : BVExpr 251 := .extract 5 251 index
    let nonzero : BVExpr 1 := .extract 250 1 (.bin upper .or (sub (.const 0) upper))
    let high : BVExpr 256 := if opcode = 0x0b then .var 10 else .const 0
    result := result.push (← binaryStep opcode high 2 [zeroExtend (.un .not nonzero) 63]
      (if opcode = 0x0b then 5 else 3))
  result := result.push (← named "word_iszero" #[256]
    (zeroExtend (.un .not (wordNonzero (.var 0))) 255))
  result := result.push (← unaryStep 0x15 (zeroExtend (.un .not (wordNonzero (.var 9))) 255))
  result := result.push (← unaryStep 0x19 (.un .not (.var 9)))
  result := result.push (← unaryStep 0x1e (.un .clz (.var 9)) 5)
  return result

end ZkEvm.Circuit
