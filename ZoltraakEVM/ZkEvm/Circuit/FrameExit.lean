import ZkEvm.Circuit.Fault

/-! RETURN and REVERT retire a frame with an immutable view of its RAM.
They charge memory growth immediately and never fetch a successor opcode.
The empty conformation authenticates only the zero length, ignoring offset. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive FrameExitRange where
  | empty | within | grow | pessimistic
  deriving DecidableEq

/-- The final three fields are RAM owner, byte offset and byte length.
Status 0 succeeds, status 1 reverts, and status 2 is exceptional failure. -/
def frameExitHalt (clock status gas owner offset size : PortWord) : Array PortWord :=
  #[constantWord 16,inputWord 0,inputWord 1,clock,status,gas,owner,offset,size]

/-- Variables 0–7 are incoming hot control; 8 and 9 are the complete
256-bit offset and length; 10 and 11 their previous stack timestamps;
12 paid memory words; 13–15 expected memory quote gas/extent/failure.
Physical input words 8–15 contain the two full EVM words. -/
def frameExitOpcode (revert : Bool) (range : FrameExitRange) :
    Except String NamedCircuit := do
  let empty := range == .empty
  let exceptional := range == .pessimistic
  let grows := range == .grow
  let opcode := if revert then 0xfd else 0xf3
  let variant := if empty then 1 else if grows then 3 else 2
  let offset : BVExpr 256 := .var 8
  let size : BVExpr 256 := .var 9
  let sizeNonzero := anyBit size
  let baseFailed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow stackHeight (scalarConstant 2)) .or
      (borrow (scalarConstant 1024) stackHeight)
  let lengthActive : BVExpr 1 := if exceptional then .un .not baseFailed else .const 1
  let offsetActive : BVExpr 1 := if empty then .const 0 else
    if exceptional then .bin lengthActive .and sizeNonzero else .const 1
  let rangeEnd : BVExpr 28 := .bin
    (.bin (zeroExtend (.extract 0 26 offset) 2) .add
      (zeroExtend (.extract 0 26 size) 2)) .add (.const 31)
  let required : BVExpr 23 := .extract 5 23 rangeEnd
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),
    (if empty then .const 0 else scalarSubtract stackHeight (scalarConstant 1)),
    scalarSubtract stackHeight (scalarConstant 2),
    (if empty || exceptional then .const 0 else zeroExtend (.extract 0 26 offset) 38),
    (if empty || exceptional then .const 0 else zeroExtend (.extract 0 26 size) 38),
    (if range == .within then zeroExtend required 41 else .const 0),
    zeroExtend lengthActive 63,zeroExtend offsetActive 63,
    (if exceptional then gated lengthActive remainingGas else .const 0)]
  let mut guards := [carry (scalarInput 3),
    gated lengthActive (timestampGuard (scalarInput 11) (scalarInput 3))]
  if !empty then guards := guards ++ [gated offsetActive
    (timestampGuard (scalarInput 10) (scalarInput 3))]
  if exceptional then guards := guards ++ [
    borrow (scalarInput 3) (scalarConstant 1),
    zeroExtend (.un .not (.bin baseFailed .or (.extract 0 1 (scalarInput 15)))) 63]
  else guards := guards ++ [zeroExtend baseFailed 63]
  if !empty && !exceptional then
    guards := guards ++ [zeroExtend (.un .not sizeNonzero) 63]
  if range == .within then
    guards := guards ++ [zeroExtend (unsignedLess
      (zeroExtend (.extract 0 21 (scalarInput 12)) 2) required) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ #[256,256] ++ Array.replicate 6 64) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let lengthBefore := if empty then Array.replicate 4 (constantWord 0) else laneInputs 12 4
  let receives := #[
    control (constantWord (opcode + if exceptional then 0 else 256 * variant))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 18),
    memory 3 (inputWord 1) (outputWord 2) (inputWord 17) lengthBefore]
  let sends := #[
    frameExitHalt (outputWord 0) (constantWord (if exceptional then 2 else if revert then 1 else 0))
      (if exceptional then constantWord 0 else if grows then inputWord 19 else inputWord 5)
      (if empty || exceptional then constantWord 0 else inputWord 1)
      (if empty || exceptional then constantWord 0 else outputWord 3)
      (if empty || exceptional then constantWord 0 else outputWord 4),
    memory 3 (inputWord 1) (outputWord 2)
      (choose 6 (inputWord 3) (inputWord 17)) lengthBefore]
  let (receives,sends) := if empty then (receives,sends) else
    (receives.push (memory 3 (inputWord 1) (outputWord 1) (inputWord 16) (laneInputs 8 4)),
     sends.push (memory 3 (inputWord 1) (outputWord 1)
       (choose 7 (inputWord 3) (inputWord 16)) (laneInputs 8 4)))
  let calls : Array CircuitCall := if grows then #[{
      callee := "memory_grow"
      arguments := #[inputWord 5,inputWord 18] ++ laneInputs 8 8
      results := #[inputWord 19,inputWord 20] }]
    else if exceptional then #[{
      callee := "memory_quote"
      arguments := #[outputWord 8,inputWord 18] ++ laneInputs 8 8
      results := #[inputWord 19,inputWord 20,inputWord 21] }]
    else #[]
  let rangeBounds := if range != .within then #[] else
    (Array.range 230).map (· + 8 * 64 + 26) ++
    (Array.range 230).map (· + 12 * 64 + 26)
  return {
    name := s!"opcode_{opcode}_{if exceptional then "pessimistic" else s!"variant_{variant}"}"
    circuit
    receives
    sends
    calls
    zeroInputs := opcodeScalarBounds ++ rangeBounds ++
      (if empty || grows then #[] else (Array.range 43).map (· + 18 * 64 + 21))
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- Eight physical workers, with no duplicate base catalogue entries. -/
def frameExitWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for revert in [false,true] do
    for range in [FrameExitRange.empty,.within,.grow,.pessimistic] do
      workers := workers.push (← frameExitOpcode revert range)
  return workers

end ZkEvm.Circuit
