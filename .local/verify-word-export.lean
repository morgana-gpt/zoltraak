import ZkEvm.Experimental.ArithmeticExport
import ZkEvm.Circuit.Components
import ZkEvm.Circuit.Memory
open Lean ZkEvm.Circuit ZkEvm.Experimental
open Std.Tactic.BVDecide

def oldValue (net : Netlist) (inputs : Array Nat) : Except String (Array Nat) := do
  let mut bits := (Array.range net.inputBits).map fun bit => inputs[bit / 64]!.testBit (bit % 64)
  for gate in net.gates do
    let value ← match gate with
      | .constant value => pure value
      | .xor left right => pure (bits[left]! ^^ bits[right]!)
      | .and left right => pure (bits[left]! && bits[right]!)
    bits := bits.push value
  return (Array.range (net.outputs.size / 64)).map fun word =>
    (List.range 64).foldl (fun value bit => value + (if bits[net.outputs[64 * word + bit]!]! then 2 ^ bit else 0)) 0

def checkMetadata (old : NamedCircuit) (fresh : WordNetlist.NamedCircuit) : Except String Unit := do
  unless old.name == fresh.name && old.circuit.inputBits == fresh.circuit.inputWords * 64 &&
      old.circuit.outputs.size == fresh.circuit.outputs.size * 64 do throw "word IR ABI layout changed"
  unless (toJson (old.zeroInputs, old.zeroOutputs, old.sends, old.receives, old.calls, old.returns)).compress ==
    (toJson (fresh.zeroInputs, fresh.zeroOutputs, fresh.sends, fresh.receives, fresh.calls, fresh.returns)).compress do
      throw "word IR ABI metadata changed"

def main : IO Unit := do
  let mut comparisons := 0
  for opcode in [1,3] do
    let operation := if opcode == 1 then (rippleAdd (.var 9 : BVExpr 256) (.var 10)).1
      else rippleSubtract (.var 9 : BVExpr 256) (.var 10)
    let .ok old := binaryStep opcode operation | throw (IO.userError "legacy arithmetic export failed")
    let fresh := ArithmeticExport.binaryArithmetic (opcode == 3)
    let .ok () := checkMetadata old fresh | throw (IO.userError "arithmetic metadata differs")
    for offset in [:32] do
      let mut input := (Array.range 25).map fun index =>
        ((index + 1) * 0x9e3779b97f4a7c15 + offset * 0xd1b54a32d192ed03) % 2 ^ 64
      input := input.set! 3 (#[0,1,2^64-1][offset % 3]!)
      input := input.set! 4 (if offset == 31 then 2^64-1 else offset)
      input := input.set! 5 (#[0,2,3,2^32-1][offset % 4]!)
      input := input.set! 6 (#[0,1,2,1024,1025,2047][offset % 6]!)
      let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy evaluation failed")
      let .ok generated := fresh.circuit.generate input | throw (IO.userError "new evaluation failed")
      unless expected == generated.outputs do throw (IO.userError s!"arithmetic output mismatch {opcode}/{offset}")
      comparisons := comparisons + 1
  let .ok old := memoryGrow | throw (IO.userError "legacy memory export failed")
  let fresh := ArithmeticExport.memoryGrow
  let .ok () := checkMetadata old fresh | throw (IO.userError "memory metadata differs")
  for oldWords in #[0,1,2^20,1482142,2^21-1] do
    for size in #[0,1,32,2^26-1] do
      let mut input := Array.replicate 10 0
      input := input.set! 0 (2^32-1)
      input := input.set! 1 oldWords
      input := input.set! 2 (2^26-1-size)
      input := input.set! 6 size
      let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy memory evaluation failed")
      let .ok generated := fresh.circuit.generate input | throw (IO.userError "new memory evaluation failed")
      unless expected == generated.outputs do throw (IO.userError s!"memory output mismatch {oldWords}/{size}")
      comparisons := comparisons + 1
  IO.println (toJson ("matched three legacy ABIs and full output vectors", comparisons)).compress
