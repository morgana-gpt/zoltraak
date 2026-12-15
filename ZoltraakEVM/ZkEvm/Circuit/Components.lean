import ZkEvm.Circuit.Scalar

/-! Explicit ports for concrete workers. These components have no generic
opcode selector and no suspended script as a local witness. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def scalarInput (id : Nat) : BVExpr 64 := .var id
def scalarConstant (n : Nat) : BVExpr 64 := .const (.ofNat 64 n)
def add64 (left right : BVExpr 64) : BVExpr 64 :=
  match left, right with
  | .const _, _ | _, .const _ => .bin left .add right
  | _, _ => (rippleAdd left right).1

def packWords : List (BVExpr 64) → (n : Nat) × BVExpr n
  | [] => ⟨0,.const 0⟩
  | x :: xs =>
    let ⟨n, rest⟩ := packWords xs
    ⟨n + 64, .append rest x rfl⟩

def wordLimbs (a : BVExpr 256) : List (BVExpr 64) :=
  (List.range 4).map fun i => .extract (64 * i) 64 a

def borrow (a b : BVExpr 64) : BVExpr 64 :=
  zeroExtend (scalarLess a b) 63

/-- Stack height has a 64-bit port carrier and an 11-bit arithmetic
value. Every opcode worker checks the discarded input bits explicitly. -/
def stackHeight : BVExpr 64 := zeroExtend (.extract 0 11 (scalarInput 6)) 53

def stackHeightBounds : Array Nat := (Array.range 53).map (· + 64 * 6 + 11)

/-- The agreed message profile admits initial frame gas strictly below 2^32. -/
def remainingGas : BVExpr 64 := zeroExtend (.extract 0 32 (scalarInput 5)) 32

def opcodeScalarBounds : Array Nat := stackHeightBounds ++ (Array.range 32).map (· + 64 * 5 + 32)

def carry (a : BVExpr 64) : BVExpr 64 :=
  zeroExtend (.extract 64 1 (BVExpr.bin (zeroExtend a 1) .add (.const 1))) 63

def inputWord := PortWord.input
def outputWord := PortWord.output
def constantWord (value : Nat) := PortWord.constant value

def memory (space : Nat) (owner index time : PortWord)
    (value : Array PortWord) : Array PortWord :=
  #[constantWord 1, constantWord space, owner, index, time] ++ value

def control (dispatch time pc gas height memoryWords : PortWord) : Array PortWord :=
  #[constantWord 2, dispatch, inputWord 0, time, inputWord 1, inputWord 2,
    pc, gas, height, inputWord 7, memoryWords]

def instructionByte (instruction : BVExpr 256) (pc : BVExpr 64) : BVExpr 64 :=
  let shift : BVExpr 8 := .append (.un .not (.extract 0 5 pc)) (.const (0 : BitVec 3)) rfl
  zeroExtend (.extract 0 8 (.shiftRight instruction shift)) 56

def codeActive (pc size : BVExpr 64) : BVExpr 1 :=
  .extract 0 1 (borrow pc size)

def gated (condition : BVExpr 1) (value : BVExpr 64) : BVExpr 64 :=
  .bin value .and (.replicate 64 condition rfl)

/-- Successful binary operation. Inputs 0–7 are scalar control fields. Variables 8–10
are instruction, top and lower words. Variables 11–14 are timestamps
and the guessed packed destination ID. Variable 15 carries the current
memory word count. All inequalities are checked
by fixed 65-bit arithmetic and explicit zero constraints. -/
def binaryStep (opcode : Nat) (operation : BVExpr 256)
    (variant : Nat := 1) (checks : List (BVExpr 64) := [])
    (cost : Nat := 3) (additionalWidths : Array Nat := #[])
    (calls : Array CircuitCall := #[]) : Except String NamedCircuit := do
  let instruction : BVExpr 256 := .var 8
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte instruction (scalarInput 4))
  let sum := operation
  let ordinary := wordLimbs sum ++ [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas (scalarConstant cost), scalarSubtract stackHeight (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 1), scalarSubtract stackHeight (scalarConstant 2),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched, zeroExtend active 63]
  let guards := checks ++ [
    borrow remainingGas (scalarConstant cost), borrow stackHeight (scalarConstant 2),
    borrow (scalarConstant 1024) stackHeight,
    carry (scalarInput 3), carry (scalarInput 4),
    timestampGuard (scalarInput 11) (scalarInput 3),
    timestampGuard (scalarInput 12) (scalarInput 3),
    gated active (timestampGuard (scalarInput 13) (scalarInput 3)),
    borrow (scalarInput 3) (scalarConstant 1),
    .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
    .shiftRight (scalarInput 14) (.const (16 : BitVec 8))]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (#[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64,64] ++ additionalWidths) expr
  let topWords := #[inputWord 12,inputWord 13,inputWord 14,inputWord 15]
  let lowWords := #[inputWord 16,inputWord 17,inputWord 18,inputWord 19]
  let codeWords := #[inputWord 8,inputWord 9,inputWord 10,inputWord 11]
  return {
    name := s!"opcode_{opcode}_variant_{variant}"
    circuit
    calls
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (constantWord (256 * variant + opcode)) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 8) (inputWord 20) topWords,
      memory 3 (inputWord 1) (outputWord 9) (inputWord 21) lowWords,
      memory 5 (inputWord 2) (outputWord 10) (inputWord 22) codeWords]
    sends := #[
      control (inputWord 23) (outputWord 4) (outputWord 5) (outputWord 6) (outputWord 7) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 8) (inputWord 3) topWords,
      memory 3 (inputWord 1) (outputWord 9) (inputWord 3) #[outputWord 0,outputWord 1,outputWord 2,outputWord 3],
      memory 5 (inputWord 2) (outputWord 10) (.select 12 (inputWord 3) (inputWord 22)) codeWords] }

/-- The old universal worker is deliberately absent from this table. -/
def components : Except String (Array NamedCircuit) := do
  let mut result ← library
  for (opcode,op) in [(1,BVBinOp.add),(3,BVBinOp.add),(22,BVBinOp.and),(23,BVBinOp.or),(24,BVBinOp.xor)] do
    let operation := if opcode = 3 then rippleSubtract (.var 9 : BVExpr 256) (.var 10)
      else if opcode = 1 then (rippleAdd (.var 9 : BVExpr 256) (.var 10)).1
      else .bin (.var 9) op (.var 10)
    result := result.push (← binaryStep opcode operation)
  for opcode in [0x1b,0x1c,0x1d] do
    let top : BVExpr 256 := .var 9
    let lower : BVExpr 256 := .var 10
    let amount : BVExpr 8 := .extract 0 8 top
    let ordinary := if opcode = 0x1b then BVExpr.shiftLeft lower amount
      else if opcode = 0x1c then .shiftRight lower amount else .arithShiftRight lower amount
    let worker ← binaryStep opcode ordinary
    result := result.push { worker with zeroInputs := worker.zeroInputs ++ (Array.range 248).map (· + 768 + 8) }
    let upper : BVExpr 248 := .extract 8 248 top
    let nonzero : BVExpr 1 := anyBit upper
    let high : BVExpr 256 := if opcode = 0x1d then
      .replicate 256 (.extract 255 1 lower) rfl else .const 0
    result := result.push (← binaryStep opcode high 2 [zeroExtend (.un .not nonzero) 63])
  return result

end ZkEvm.Circuit
