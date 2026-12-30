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
  let mut cases : Array Json := #[]
  let mut abis : Array Json := #[]
  for opcode in [1,3] do
    let operation := if opcode == 1 then (rippleAdd (.var 9 : BVExpr 256) (.var 10)).1
      else rippleSubtract (.var 9 : BVExpr 256) (.var 10)
    let .ok old := binaryStep opcode operation | throw (IO.userError "legacy arithmetic export failed")
    let fresh := ArithmeticExport.binaryArithmetic (opcode == 3)
    let .ok () := checkMetadata old fresh | throw (IO.userError "arithmetic metadata differs")
    abis := abis.push (toJson old)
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
      cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
      comparisons := comparisons + 1
    for offset in [:32] do
      let mut input := (Array.range 25).map fun index => ((index + 1) * 0x9e3779b97f4a7c15 + offset) % 2 ^ 64
      input := input.set! 3 10000
      input := input.set! 4 offset
      input := input.set! 5 1000000
      input := input.set! 6 4
      input := input.set! 20 0
      input := input.set! 21 0
      input := input.set! 22 0
      let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy valid arithmetic failed")
      let .ok generated := fresh.generate input | throw (IO.userError "new valid arithmetic failed")
      unless expected == generated.outputs do throw (IO.userError "valid arithmetic outputs differ")
      cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
      comparisons := comparisons + 1
    for pc in #[0,1,31,32,33,255,256,2^32-1,2^64-2] do
      for gas in #[2,3,2^32-1] do
        for height in #[1,2,1024,1025] do
          let mut input := (Array.range 25).map fun index => ((index + 1) * 0x9e3779b97f4a7c15) % 2 ^ 64
          input := input.set! 3 10000
          input := input.set! 4 pc
          input := input.set! 5 gas
          input := input.set! 6 height
          input := input.set! 20 0
          input := input.set! 21 0
          input := input.set! 22 0
          input := input.set! 24 17
          let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy boundary-grid failed")
          let .ok generated := fresh.circuit.generate input | throw (IO.userError "new boundary-grid failed")
          unless expected == generated.outputs do throw (IO.userError "boundary-grid outputs differ")
          cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
          comparisons := comparisons + 1
    for badTimestamp in #[20,21,22] do
      let mut input := Array.replicate 25 0
      input := input.set! 3 10000
      input := input.set! 4 256
      input := input.set! 5 1000000
      input := input.set! 6 4
      input := input.set! badTimestamp 10000
      let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy timestamp boundary failed")
      cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
      comparisons := comparisons + 1
    let mut input := Array.replicate 25 0
    input := input.set! 3 (2^64-2)
    input := input.set! 4 (2^64-2)
    input := input.set! 5 3
    input := input.set! 6 1024
    let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy full-width boundary failed")
    cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
    comparisons := comparisons + 1
  let .ok old := memoryGrow | throw (IO.userError "legacy memory export failed")
  let fresh := ArithmeticExport.memoryGrow
  let .ok () := checkMetadata old fresh | throw (IO.userError "memory metadata differs")
  abis := abis.push (toJson old)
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
      cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
      comparisons := comparisons + 1
  for oldWords in #[0,1,1024] do
    let mut input := Array.replicate 10 0
    input := input.set! 0 1000000
    input := input.set! 1 oldWords
    input := input.set! 2 (32 * oldWords)
    input := input.set! 6 32
    let .ok expected := oldValue old.circuit input | throw (IO.userError "legacy valid memory failed")
    let .ok generated := fresh.generate input | throw (IO.userError "new valid memory failed")
    unless expected == generated.outputs do throw (IO.userError "valid memory outputs differ")
    cases := cases.push (Json.mkObj [("name",toJson old.name),("inputs",toJson input),("outputs",toJson expected)])
    comparisons := comparisons + 1
  IO.FS.writeFile "/home/codex/work/lean-agents/word-netlist-importer/.local/legacy-cases.json" (Json.mkObj [("abis",toJson abis),("cases",toJson cases)]).compress
  IO.println (toJson ("matched three legacy ABIs and full output vectors", comparisons)).compress
