import ZkEvm.Experimental.WordNetlist

/-! Operation-preserving versions of existing arithmetic components. Their
input/output word ordering and port metadata follow the current component ABI.
This file does not select protocol chiplets or claim a proved legacy lowering.
-/
set_option autoImplicit false
namespace ZkEvm.Experimental.ArithmeticExport
open WordNetlist
open ZkEvm.Circuit

private def input := Operand.input
private def constant := Operand.constant
private def invertedFlag (flag : Operand) := Operand.xor flag (.constant 1)
private def inputs (first count : Nat) : Array Operand :=
  (Array.range count).map (fun index => input (first + index))
private def inPort := PortWord.input
private def outPort := PortWord.output
private def constPort := PortWord.constant
private def inputPorts (first count : Nat) : Array PortWord :=
  (Array.range count).map (fun index => inPort (first + index))

private def control (dispatch clock pc gas height : PortWord) : Array PortWord :=
  #[constPort 2, dispatch, inPort 0, clock, inPort 1, inPort 2,
    pc, gas, height, inPort 7, inPort 24]

private def memory (space : Nat) (index time : PortWord)
    (value : Array PortWord) : Array PortWord :=
  #[constPort 1, constPort space, inPort (if space == 5 then 2 else 1), index, time] ++ value

/-- Actual optimistic ADD/SUB component, including scalar bookkeeping and
fetched successor dispatch. `isSubtract` is a public source choice. -/
def binaryArithmetic (isSubtract : Bool) : WordNetlist.NamedCircuit := Id.run do
  let opcode := if isSubtract then 3 else 1
  let build : Build (Array Operand) := do
    let result ← emit (.addChain (inputs 12 4) (inputs 16 4) isSubtract)
    let clock ← emitOne (.add (input 3) (constant 1) 64)
    let pc ← emitOne (.add (input 4) (constant 1) 64)
    let gas ← emitOne (.slice (input 5) 0 32)
    let height ← emitOne (.slice (input 6) 0 11)
    let gasAfter ← emitOne (.subtract gas (constant 3) 64)
    let heightOne ← emitOne (.subtract height (constant 1) 64)
    let heightTwo ← emitOne (.subtract height (constant 2) 64)
    let codeIndex ← emitOne (.shiftRight (input 4) 5)
    let byteOffset ← emitOne (.slice (input 4) 0 5)
    let reversed ← emitOne (.subtract (constant 31) byteOffset 5)
    let bitOffset ← emitOne (.shiftLeft reversed 3)
    let fetched ← emitOne (.window (inputs 8 4) bitOffset 8)
    let gasBorrow ← emitOne (.unsignedLess gas (constant 3))
    let heightBorrow ← emitOne (.unsignedLess height (constant 2))
    let heightOverflow ← emitOne (.unsignedLess (constant 1024) height)
    let clockCarry ← emitOne (.unsignedLess clock (input 3))
    let pcCarry ← emitOne (.unsignedLess pc (input 4))
    let topTime ← emitOne (.unsignedLess (input 20) (input 3))
    let lowerTime ← emitOne (.unsignedLess (input 21) (input 3))
    let codeTime ← emitOne (.unsignedLess (input 22) (input 3))
    let zeroClock ← emitOne (.unsignedLess (input 3) (constant 1))
    return result ++ #[clock, pc, gasAfter, heightOne, heightOne, heightTwo,
      codeIndex, fetched, constant 1, gasBorrow, heightBorrow, heightOverflow,
      clockCarry, pcCarry, invertedFlag topTime, invertedFlag lowerTime,
      invertedFlag codeTime, zeroClock]
  let (outputs, built) := build.run {}
  return {
    name := opcodeComponentName opcode "variant_1"
    circuit := ⟨25, built.instructions, outputs⟩
    zeroInputs := (Array.range 53).map (· + 64 * 6 + 11) ++
      (Array.range 32).map (· + 64 * 5 + 32)
    zeroOutputs := (Array.range (64 * 9)).map (· + 64 * 13)
    receives := #[
      control (constPort opcode) (inPort 3) (inPort 4) (inPort 5) (inPort 6),
      memory 3 (outPort 8) (inPort 20) (inputPorts 12 4),
      memory 3 (outPort 9) (inPort 21) (inputPorts 16 4),
      memory 5 (outPort 10) (inPort 22) (inputPorts 8 4)]
    sends := #[
      control (outPort 11) (outPort 4) (outPort 5) (outPort 6) (outPort 7),
      memory 3 (outPort 8) (inPort 3) (inputPorts 12 4),
      memory 3 (outPort 9) (inPort 3) #[outPort 0, outPort 1, outPort 2, outPort 3],
      memory 5 (outPort 10) (.select 12 (inPort 3) (inPort 22)) (inputPorts 8 4)] }

/-- Actual general memory-growth helper. The source product is21×22→43;
lowering it into a narrower fixed engine is an explicit later compiler step. -/
def memoryGrow : WordNetlist.NamedCircuit := Id.run do
  let build : Build (Array Operand) := do
    let gas ← emitOne (.slice (input 0) 0 32)
    let old ← emitOne (.slice (input 1) 0 21)
    let offset ← emitOne (.slice (input 2) 0 26)
    let count ← emitOne (.slice (input 6) 0 26)
    let endpoint ← emitOne (.add offset count 28)
    let rounded ← emitOne (.add endpoint (constant 31) 28)
    let required ← emitOne (.slice rounded 5 23)
    let extent ← emitOne (.slice required 0 21)
    let delta ← emitOne (.subtract extent old 21)
    let extentSum ← emitOne (.add extent old 22)
    let product ← emitOne (.integerProduct delta extentSum 21 22)
    let oldLow ← emitOne (.slice old 0 9)
    let square ← emitOne (.integerProduct oldLow oldLow 9 9)
    let remainder ← emitOne (.slice square 0 9)
    let numerator ← emitOne (.add product remainder 43)
    let quadratic ← emitOne (.slice numerator 9 34)
    let twiceDelta ← emitOne (.shiftLeft delta 1)
    let linear ← emitOne (.add twiceDelta delta 35)
    let cost ← emitOne (.add linear quadratic 35)
    let gasAfter ← emitOne (.subtract gas cost 64)
    let gasBorrow ← emitOne (.unsignedLess gas cost)
    let grows ← emitOne (.unsignedLess old extent)
    let highRequired ← emitOne (.slice required 21 2)
    let nonempty ← emitOne (.unsignedLess (constant 0) count)
    return #[gasAfter, extent, gasBorrow, invertedFlag grows, highRequired, invertedFlag nonempty]
  let (outputs, built) := build.run {}
  return {
    name := "memory_grow"
    circuit := ⟨10, built.instructions, outputs⟩
    returns := some 2
    zeroInputs := (Array.range 32).map (· + 32) ++
      (Array.range 43).map (· + 64 + 21) ++
      (Array.range 230).map (· + 128 + 26) ++
      (Array.range 230).map (· + 384 + 26)
    zeroOutputs := (Array.range 256).map (· + 128) }

def components : Array WordNetlist.NamedCircuit :=
  #[binaryArithmetic false, binaryArithmetic true, memoryGrow]

end ZkEvm.Experimental.ArithmeticExport
