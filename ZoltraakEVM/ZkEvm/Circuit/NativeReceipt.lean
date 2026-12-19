import ZkEvm.Circuit.EcrecoverPrecompile

/-! Version2 external-native I/O transport. These workers bind the actual
native request, descriptor and every covering input/output RAM word to public
rows. They do not implement the native function: every receipt must be checked
by the independently selected native implementation before accepting a proof.
Input and output word indices are zero based. The input slice is reconstructed
from the public low-five-bit byte offset and exact length. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Literal public domain shared with NativeReceiptV2. -/
def nativeReceiptV2Tag : Nat := 0x4e41544956453231
/-- Private cursor domains; neither is a public receipt. -/
def nativeReceiptInputTag : Nat := 0x4e41544956454931
def nativeReceiptOutputTag : Nat := 0x4e41544956454f31

/-- Cursor payload19: run,child,start,current,address3,gasIn,gasOut,status,
low5,inputLength,outputLength,sourceNamespace,sourceOwner,sourceBase,
inputWordCount,outputWordCount,index. Status1 is success;0 is native failure. -/
def nativeReceiptCursor (tag : Nat) (clock index : PortWord) : Array PortWord :=
  (#[constantWord tag] ++ laneInputs 0 19) |>.set! 4 clock |>.set! 19 index

/-- Begin ABI12: run,child,start,gasIn,namespace,sourceOwner,byteOffset,
inputLength,descriptorPreviousClock,status,gasOut,outputLength.
The public checker decides native status/gas/output; these are candidate advice
bound into the actual public header and halt, never a private output oracle. -/
def nativeReceiptBegin (address : Nat) : Except String NamedCircuit := do
  let nonempty := anyBit (scalarInput 7)
  let low : BVExpr 5 := .extract 0 5 (scalarInput 6)
  let lowWide : BVExpr 65 := zeroExtend low 60
  let span : BVExpr 65 := .bin (zeroExtend (scalarInput 7) 1) .add lowWide
  let rounded : BVExpr 65 := .bin span .add (.const 31)
  let outputRounded : BVExpr 65 := .bin (zeroExtend (scalarInput 11) 1) .add (.const 31)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 6) 1) .add
    (zeroExtend (scalarInput 7) 1)
  let succeeds : BVExpr 1 := .extract 0 1 (scalarInput 9)
  let validSpace := .bin (.un .not (anyBit (scalarInput 4))) .or
    (.un .not (anyBit (.bin (scalarInput 4) .xor (.const 2))))
  let ordinary := [add64 (scalarInput 2) (.const 1),zeroExtend low 59,
    .shiftRight (scalarInput 6) (.const (5 : BitVec 8)),
    scalarChoice nonempty (zeroExtend (.extract 5 60 rounded) 4) (.const 0),
    zeroExtend (.extract 5 60 outputRounded) 4]
  let guards := [carry (scalarInput 2),borrow (scalarInput 2) (.const 1),
    borrow (scalarInput 1) (.const 1),timestampGuard (scalarInput 8) (scalarInput 2),
    borrow (scalarInput 3) (scalarInput 10),zeroExtend (.un .not validSpace) 63,
    gated nonempty (zeroExtend (.extract 64 1 endpoint) 63),
    gated (.un .not succeeds) (scalarInput 10),
    gated (.un .not succeeds) (scalarInput 11)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 5,inputWord 6,inputWord 7,inputWord 4]
  let cursor := #[constantWord nativeReceiptInputTag,inputWord 0,inputWord 1,inputWord 2,
    outputWord 0,constantWord address,constantWord 0,constantWord 0,inputWord 3,
    inputWord 10,inputWord 9,outputWord 1,inputWord 7,inputWord 11,inputWord 4,
    inputWord 5,outputWord 2,outputWord 3,outputWord 4,constantWord 0]
  return {
    name := s!"native_external_v2_begin_{address}"
    circuit := ← lower (Array.replicate 12 64) expression
    zeroInputs := copyScalarBounds 3 32 ++ copyScalarBounds 9 1
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[#[constantWord 30,inputWord 0,inputWord 1,inputWord 2,
      constantWord address,constantWord 0,constantWord 0,inputWord 3,
      constantWord 0,constantWord 0,constantWord 0],
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 8) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,cursor] }

/-- Input visit ABI24: cursor19,sourceWord4,previousClock. Each actual covering
word is read exactly once, its complete value is public, and its timestamp
strictly advances. No byte outside an actual covering word is invented. -/
def nativeReceiptRead : Except String NamedCircuit := do
  let index : BVExpr 65 := .bin (zeroExtend (scalarInput 15) 1) .add
    (zeroExtend (scalarInput 18) 1)
  let ordinary := [add64 (scalarInput 3) (.const 1),
    add64 (scalarInput 18) (.const 1),.extract 0 64 index]
  let guards := [carry (scalarInput 3),carry (scalarInput 18),
    zeroExtend (.extract 64 1 index) 63,
    timestampGuard (scalarInput 23) (scalarInput 3),
    timestampGuard (scalarInput 18) (scalarInput 16)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let record := fun time => copyMemory (inputWord 13) (inputWord 14) (outputWord 2)
    time (laneInputs 19 4)
  return {
    name := "native_external_v2_read"
    circuit := ← lower (Array.replicate 24 64) expression
    receives := #[nativeReceiptCursor nativeReceiptInputTag (inputWord 3) (inputWord 18),
      record (inputWord 23)]
    sends := #[nativeReceiptCursor nativeReceiptInputTag (outputWord 0) (outputWord 1),
      record (inputWord 3),
      #[constantWord nativeReceiptV2Tag,constantWord 2,inputWord 0,inputWord 1,
        inputWord 2,constantWord 0,inputWord 18] ++ laneInputs 19 4]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- No clock changes at the input/output boundary. The cursor index is reset
only after exact input-count exhaustion. -/
def nativeReceiptInputsDone : Except String NamedCircuit := do
  return {
    name := "native_external_v2_inputs_done"
    circuit := ← lower (Array.replicate 19 64)
      (.bin (scalarInput 18) .xor (scalarInput 16))
    receives := #[nativeReceiptCursor nativeReceiptInputTag (inputWord 3) (inputWord 18)]
    sends := #[nativeReceiptCursor nativeReceiptOutputTag (inputWord 3) (constantWord 0)]
    zeroOutputs := Array.range 64 }

/-- Output visit ABI28: cursor19,oldOutputWord4,previousClock,newOutputWord4.
The old row must be genuinely supplied; the checker requires zero right padding
in the final public word. Candidate bytes do not supply a missing RAM row. -/
def nativeReceiptWrite : Except String NamedCircuit := do
  let ordinary := [add64 (scalarInput 3) (.const 1),add64 (scalarInput 18) (.const 1)]
  let guards := [carry (scalarInput 3),carry (scalarInput 18),
    timestampGuard (scalarInput 23) (scalarInput 3),
    timestampGuard (scalarInput 18) (scalarInput 17)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "native_external_v2_write"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[nativeReceiptCursor nativeReceiptOutputTag (inputWord 3) (inputWord 18),
      memory 0 (inputWord 1) (inputWord 18) (inputWord 23) (laneInputs 19 4)]
    sends := #[nativeReceiptCursor nativeReceiptOutputTag (outputWord 0) (outputWord 1),
      memory 0 (inputWord 1) (inputWord 18) (inputWord 3) (laneInputs 24 4),
      #[constantWord nativeReceiptV2Tag,constantWord 2,inputWord 0,inputWord 1,
        inputWord 2,constantWord 1,inputWord 18] ++ laneInputs 24 4]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- End clock is the actual cursor clock: begin and every RAM visit advanced it.
Header15 and word11 rows share a literal public domain; header.end>start≥1
makes its sixth word distinct from the word-row direction0/1. -/
def nativeReceiptFinish : Except String NamedCircuit := do
  let succeeds : BVExpr 1 := .extract 0 1 (scalarInput 9)
  let ordinary := [scalarChoice succeeds (.const 0) (.const 2),
    scalarChoice (anyBit (scalarInput 12)) (scalarInput 1) (.const 0)]
  let guards := [.bin (scalarInput 18) .xor (scalarInput 17),
    timestampGuard (scalarInput 2) (scalarInput 3)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "native_external_v2_finish"
    circuit := ← lower (Array.replicate 19 64) expression
    receives := #[nativeReceiptCursor nativeReceiptOutputTag (inputWord 3) (inputWord 18)]
    sends := #[#[constantWord nativeReceiptV2Tag,constantWord 2,inputWord 0,inputWord 1,
      inputWord 2,inputWord 3,inputWord 4,inputWord 5,inputWord 6,inputWord 7,
      inputWord 8,inputWord 9,inputWord 10,inputWord 11,inputWord 12],
      #[constantWord 16,inputWord 0,inputWord 1,inputWord 3,outputWord 0,inputWord 8,
        outputWord 1,constantWord 0,inputWord 12]]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def nativeReceiptWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for address in [1,6,7,8,10] do
    workers := workers.push (← nativeReceiptBegin address)
  return workers ++ #[← nativeReceiptRead,← nativeReceiptInputsDone,
    ← nativeReceiptWrite,← nativeReceiptFinish]

end ZkEvm.Circuit
