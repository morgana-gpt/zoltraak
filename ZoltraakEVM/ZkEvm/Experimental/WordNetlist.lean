import ZkEvm.Circuit.Export

/-! Versioned operation-preserving export for the experimental word backend.
This representation precedes Boolean lowering. Its instruction names describe
source operations, not protocol chiplet IDs. Constants and XOR remain affine
operands; each instruction declares its explicit result-word slots.
-/
set_option autoImplicit false
namespace ZkEvm.Experimental.WordNetlist
open Lean

inductive Operand where
  | input (word : Nat)
  | result (word : Nat)
  | constant (value : Nat)
  | xor (left right : Operand)
  deriving ToJson, FromJson, Inhabited

def Operand.read (inputs results : Array Nat) : Operand → Except String Nat
  | .input index => match inputs[index]? with
    | some value => .ok value
    | none => .error "word IR input reference"
  | .result index => match results[index]? with
    | some value => .ok value
    | none => .error "word IR forward result reference"
  | .constant value => if value < 2 ^ 64 then .ok value else .error "word IR constant width"
  | .xor left right => do return Nat.xor (← left.read inputs results) (← right.read inputs results)

inductive Operation where
  | add (left right : Operand) (width : Nat)
  | subtract (left right : Operand) (width : Nat)
  | unsignedLess (left right : Operand)
  | bitAnd (left right : Operand)
  | slice (value : Operand) (first width : Nat)
  | shiftLeft (value : Operand) (amount : Nat)
  | shiftRight (value : Operand) (amount : Nat)
  /-- Little-endian word vector, dynamic bit offset, at most64output bits. -/
  | window (words : Array Operand) (first : Operand) (width : Nat)
  /-- Modular multi-limb ADD/SUB. Internal carries are not result slots. -/
  | addChain (left right : Array Operand) (subtract : Bool)
  | integerProduct (left right : Operand) (leftWidth rightWidth : Nat)
  deriving ToJson, FromJson

def Operation.resultCount : Operation → Nat
  | .addChain left _ _ => left.size
  | _ => 1

structure Instruction where
  operation : Operation
  /-- First slot in the component-local result-word array. -/
  resultStart : Nat
  deriving ToJson, FromJson

def Operation.eval (inputs results : Array Nat) (operation : Operation) : Except String (Array Nat) := do
  let read := Operand.read inputs results
  match operation with
  | .add left right width =>
    unless 0 < width && width ≤ 64 do throw "word IR addition width"
    return #[(← read left) + (← read right) |>.mod (2 ^ width)]
  | .subtract left right width =>
    unless 0 < width && width ≤ 64 do throw "word IR subtraction width"
    let modulus := 2 ^ width
    return #[(modulus + (← read left) % modulus - (← read right) % modulus) % modulus]
  | .unsignedLess left right => return #[if (← read left) < (← read right) then 1 else 0]
  | .bitAnd left right => return #[Nat.land (← read left) (← read right)]
  | .slice value first width =>
    unless first + width ≤ 64 do throw "word IR slice width"
    return #[Nat.shiftRight (← read value) first % (2 ^ width)]
  | .shiftLeft value amount =>
    let operand ← read value
    return #[if amount < 64 then Nat.shiftLeft operand amount % (2 ^ 64) else 0]
  | .shiftRight value amount => return #[Nat.shiftRight (← read value) amount]
  | .window words first width =>
    unless width ≤ 64 do throw "word IR window width"
    let offset ← read first
    if offset ≥ 64 * words.size then return #[0]
    let mut combined := 0
    for index in [:words.size] do
      combined := combined + (← read words[index]!) * 2 ^ (64 * index)
    return #[Nat.shiftRight combined offset % (2 ^ width)]
  | .addChain left right isSubtract =>
    unless left.size == right.size && !left.isEmpty do throw "word IR add chain shape"
    let mut carry := if isSubtract then 1 else 0
    let mut output := #[]
    for index in [:left.size] do
      let first ← read left[index]!
      let second ← read right[index]!
      let second := if isSubtract then 2 ^ 64 - 1 - second else second
      let sum := first + second + carry
      output := output.push (sum % (2 ^ 64))
      carry := sum / (2 ^ 64)
    return output
  | .integerProduct left right leftWidth rightWidth =>
    unless 0 < leftWidth && 0 < rightWidth && leftWidth + rightWidth ≤ 64 do
      throw "word IR integer product width"
    let first ← read left
    let second ← read right
    unless first < 2 ^ leftWidth && second < 2 ^ rightWidth do
      throw "word IR integer product operand range"
    return #[first * second]

structure Program where
  inputWords : Nat
  instructions : Array Instruction
  outputs : Array Operand
  deriving ToJson, FromJson

structure Generated where
  results : Array Nat
  outputs : Array Nat
  deriving ToJson

def Program.generate (program : Program) (inputs : Array Nat) : Except String Generated := do
  unless inputs.size == program.inputWords && inputs.all (· < 2 ^ 64) do
    throw "word IR input word layout"
  let mut results := #[]
  for instruction in program.instructions do
    unless instruction.resultStart == results.size do throw "word IR SSA result layout"
    let output ← instruction.operation.eval inputs results
    unless output.size == instruction.operation.resultCount do throw "word IR result count"
    results := results ++ output
  return { results, outputs := ← program.outputs.mapM (Operand.read inputs results) }

structure NamedCircuit where
  schemaVersion : Nat := 1
  name : String
  circuit : Program
  zeroInputs : Array Nat := #[]
  zeroOutputs : Array Nat := #[]
  sends : Array (Array Circuit.PortWord) := #[]
  receives : Array (Array Circuit.PortWord) := #[]
  calls : Array Circuit.CircuitCall := #[]
  returns : Option Nat := none
  deriving ToJson, FromJson

private def checkZeroBits (values : Array Nat) (indices : Array Nat) : Except String Unit := do
  for bit in indices do
    let some word := values[bit / 64]? | throw "word IR zero-pin reference"
    unless !(word.testBit (bit % 64)) do throw "word IR zero-pin violation"

def NamedCircuit.generate (component : NamedCircuit) (inputs : Array Nat) : Except String Generated := do
  unless component.schemaVersion == 1 do throw "word IR schema version"
  checkZeroBits inputs component.zeroInputs
  let generated ← component.circuit.generate inputs
  checkZeroBits generated.outputs component.zeroOutputs
  return generated

structure BuildState where
  instructions : Array Instruction := #[]
  resultWords : Nat := 0

abbrev Build := StateM BuildState

def emit (operation : Operation) : Build (Array Operand) := do
  let state ← get
  let first := state.resultWords
  set ({
    instructions := state.instructions.push ⟨operation, first⟩
    resultWords := first + operation.resultCount } : BuildState)
  return (Array.range operation.resultCount).map (fun index => .result (first + index))

def emitOne (operation : Operation) : Build Operand := do
  return (← emit operation)[0]!

end ZkEvm.Experimental.WordNetlist
