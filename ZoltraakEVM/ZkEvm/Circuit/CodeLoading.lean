import ZkEvm.Circuit.CallEntry

/-! Immutable code loading. One word scanner constructs the JUMPDEST bitmap
and first-word delegation properties. A generic Keccak job hashes the declared
bytes; the client must bind its digest to the authenticated expectation. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def codeEmptyDigest : Array PortWord :=
  #[constantWord 0x7bfad8045d85a470,constantWord 0xe500b653ca82273b,
    constantWord 0x927e7db2dcc703c0,constantWord 0xc5d2460186f7233c]

/-- Job fields: run, client ticket, clock, byte size, source kind,
source RAM owner and byte address. Kinds0/1 are direct/snapshot;2 is the
once-only root authorization for the canonical empty property record. -/
def codeLoadRequest (kind : PortWord) (size : PortWord) : Array PortWord :=
  #[constantWord 36,inputWord 0,inputWord 1,inputWord 2,size,kind,inputWord 5,inputWord 6]

def codeReady (run ticket clock handle size : PortWord) (digest : Array PortWord) : Array PortWord :=
  #[constantWord 40,run,ticket,clock,handle,size] ++ digest

/-- A single root authorization declares only empty-handle property7/0.
Empty raw code and bitmap have no words. Jobs never repeat this declaration. -/
def codeEmptyAnchor : Except String NamedCircuit := do
  let zero := Array.replicate 4 (constantWord 0)
  return {
    name := "code_empty_anchor"
    circuit := ← lower #[64] (scalarInput 0)
    receives := #[#[constantWord 36,constantWord 0,constantWord 0,inputWord 0,
        constantWord 0,constantWord 2,constantWord 0,constantWord 0],
      memory 7 (constantWord 0) (constantWord 0) (inputWord 0) zero]
    sends := #[memory 7 (constantWord 0) (constantWord 0) (constantWord 0) zero] }

def codeLoadEmpty : Except String NamedCircuit := do
  return {
    name := "code_load_empty"
    circuit := ← lower (Array.replicate 7 64) (scalarInput 0)
    zeroInputs := copyScalarBounds 4 1
    receives := #[codeLoadRequest (inputWord 4) (constantWord 0)]
    sends := #[codeReady (inputWord 0) (inputWord 1) (inputWord 2)
      (constantWord 0) (constantWord 0) codeEmptyDigest] }

def codeScanCursor (snapshot : Bool) (clock handle size index remaining skip : PortWord) : Array PortWord :=
  #[constantWord 37,inputWord 0,inputWord 1,clock,handle,size,index,remaining,skip,
    constantWord (if snapshot then 1 else 0)]

/-- Nonempty jobs allocate one globally fresh handle. Direct jobs declare
private byte preimages; snapshots first copy into fresh RAM with that handle. -/
def codeLoadStart (snapshot : Bool) : Except String NamedCircuit := do
  let size := scalarInput 3
  let words := add64 (.shiftRight size (.const (5 : BitVec 8)))
    (zeroExtend (anyBit (.extract 0 5 size)) 63)
  let sourceEnd : BVExpr 27 := .bin (zeroExtend (.extract 0 26 (scalarInput 6)) 1)
    .add (zeroExtend (.extract 0 26 size) 1)
  let ordinary := [add64 (scalarInput 7) (.const 1),add64 (scalarInput 2) (.const 1),words]
  let mut guards := [zeroExtend (.un .not (anyBit size)) 63,
    zeroExtend (.un .not (anyBit (scalarInput 7))) 63,carry (scalarInput 7)]
  if snapshot then guards := guards ++ [carry (scalarInput 2),
    borrow (.const 49152) size,zeroExtend (.extract 26 1 sourceEnd) 63,
    zeroExtend (.un .not (anyBit (.bin (scalarInput 7) .xor (scalarInput 5)))) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let request := if snapshot then codeLoadRequest (constantWord 1) (inputWord 3) else
    #[constantWord 36,inputWord 0,inputWord 1,inputWord 2,inputWord 3,
      constantWord 0,constantWord 0,constantWord 0]
  return {
    name := if snapshot then "code_load_snapshot" else "code_load_direct"
    circuit := ← lower (Array.replicate 8 64) expression
    zeroInputs := if snapshot then copyScalarBounds 3 16 ++ copyScalarBounds 6 26 else #[]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[request,#[constantWord 27,inputWord 7]]
    sends := #[#[constantWord 27,outputWord 0]] ++
      (if snapshot then #[
        #[constantWord 39,inputWord 0,inputWord 1,inputWord 7,inputWord 3,inputWord 2],
        #[constantWord 17,inputWord 0,inputWord 2,outputWord 1,constantWord 0,inputWord 5,
          inputWord 6,inputWord 7,constantWord 0,inputWord 3,inputWord 3,constantWord 0],
        #[constantWord 5,constantWord 0,inputWord 0,inputWord 7,outputWord 2,constantWord (2^64-1)]]
      else #[codeScanCursor false (inputWord 2) (inputWord 7) (inputWord 3)
        (constantWord 0) (inputWord 3) (constantWord 0)]) }

def codeLoadAfterCopy : Except String NamedCircuit := do
  return {
    name := "code_load_after_copy"
    circuit := ← lower (Array.replicate 6 64)
      (timestampGuard (scalarInput 4) (scalarInput 5))
    zeroOutputs := Array.range 64
    receives := #[#[constantWord 39] ++ laneInputs 0 5,
      #[constantWord 6,inputWord 0,inputWord 4,inputWord 5]]
    sends := #[codeScanCursor true (inputWord 5) (inputWord 2) (inputWord 3)
      (constantWord 0) (inputWord 3) (constantWord 0)] }

/-- Compute one bitmap word and carried PUSH countdown. Padding bytes
are inactive; a truncated PUSH may finish with a nonzero countdown. -/
def codeWordBitmap (word : BVExpr 256) (count initialSkip : BVExpr 6) : BVExpr 32 × BVExpr 6 := Id.run do
  let mut bitmap : BVExpr 32 := .const 0
  let mut skip := initialSkip
  for index in List.range 32 do
    let byte : BVExpr 8 := .extract (248 - 8 * index) 8 word
    let live := unsignedLess (.const (.ofNat 6 index)) count
    let skipping := anyBit skip
    let instruction := BVExpr.bin live .and (.un .not skipping)
    let jumpdest := BVExpr.bin instruction .and
      (.un .not (anyBit (.bin byte .xor (.const 0x5b))))
    bitmap := .bin bitmap .xor (.un (.rotateLeft index) (zeroExtend jumpdest 31))
    let push := BVExpr.un .not (anyBit (.bin (.extract 5 3 byte) .xor (.const 3)))
    let pushWidth : BVExpr 6 := .bin (zeroExtend (.extract 0 5 byte) 1) .add (.const 1)
    let afterData := storageSelect (.bin live .and skipping)
      (rippleSubtract skip (.const 1)) skip
    skip := storageSelect (.bin instruction .and push) pushWidth afterData
  return (bitmap,skip)

def codeDelegationProperty (word : BVExpr 256) (size : BVExpr 64) : BVExpr 256 :=
  let designation := BVExpr.bin (.un .not (anyBit (.bin size .xor (.const 23)))) .and
    (.un .not (anyBit (.bin (.extract 232 24 word) .xor (.const 0xef0100))))
  let target : BVExpr 160 := .bin (.extract 72 160 word) .and (.replicate 160 designation rfl)
  .append (.const (0 : BitVec 95)) (.append designation target rfl) rfl

/-- Inputs0–7 cursor fields; variable8 is the raw EVM word. Scalars9–12
are future raw/bitmap/property final timestamps and the current snapshot
timestamp. First-word variants consume literal index/skip0 and remaining=size. -/
def codeScanWord (snapshot first : Bool) : Except String NamedCircuit := do
  let size := scalarInput 4
  let index := if first then scalarConstant 0 else scalarInput 5
  let remaining := if first then size else scalarInput 6
  let skip : BVExpr 6 := if first then .const 0 else .extract 0 6 (scalarInput 7)
  let count : BVExpr 6 := storageSelect (scalarLess remaining (.const 32))
    (.extract 0 6 remaining) (.const 32)
  let word : BVExpr 256 := .var 8
  let (bitmap,nextSkip) := codeWordBitmap word count skip
  let property := if first then codeDelegationProperty word size else .const 0
  let ordinary := [add64 (scalarInput 2) (.const 1),add64 index (.const 1),
    scalarSubtract remaining (zeroExtend count 58),zeroExtend nextSkip 58,
    zeroExtend bitmap 32] ++ wordLimbs property
  let mut guards := [carry (scalarInput 2),zeroExtend (.un .not (anyBit remaining)) 63]
  if !first then guards := guards ++ [zeroExtend (.un .not (anyBit index)) 63,
    zeroExtend (unsignedLess (.const 32) skip) 63]
  if snapshot then guards := guards ++ [timestampGuard (scalarInput 12) (scalarInput 2)]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let raw := laneInputs 8 4
  let bitmapValue := #[outputWord 4,constantWord 0,constantWord 0,constantWord 0]
  let currentIndex := if first then constantWord 0 else inputWord 5
  let mut receives := #[codeScanCursor snapshot (inputWord 2) (inputWord 3) (inputWord 4)
      currentIndex (if first then inputWord 4 else inputWord 6)
      (if first then constantWord 0 else inputWord 7),
    memory 5 (inputWord 3) currentIndex (inputWord 12) raw,
    memory 1 (inputWord 3) currentIndex (inputWord 13) bitmapValue]
  let mut sends := #[codeScanCursor snapshot (outputWord 0) (inputWord 3) (inputWord 4)
      (outputWord 1) (outputWord 2) (outputWord 3),
    memory 5 (inputWord 3) currentIndex (constantWord 0) raw,
    memory 1 (inputWord 3) currentIndex (constantWord 0) bitmapValue]
  if first then
    receives := receives.push (memory 7 (inputWord 3) (constantWord 0) (inputWord 14) (laneOutputs 5 4))
    sends := sends.push (memory 7 (inputWord 3) (constantWord 0) (constantWord 0) (laneOutputs 5 4))
  if snapshot then
    receives := receives.push (memory 0 (inputWord 3) currentIndex (inputWord 15) raw)
    sends := sends.push (memory 0 (inputWord 3) currentIndex (inputWord 2) raw)
  return {
    name := s!"code_scan_{if snapshot then "snapshot" else "direct"}_{if first then "first" else "rest"}"
    circuit := ← lower (Array.replicate 8 64 ++ #[256,64,64,64,64]) expression
    receives
    sends
    zeroInputs := if first then #[] else copyScalarBounds 5 59 ++ copyScalarBounds 7 6
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def codeScanDone : Except String NamedCircuit := do
  return {
    name := "code_scan_done"
    circuit := ← lower (Array.replicate 9 64) (scalarInput 2)
    receives := #[#[constantWord 37,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,
      inputWord 5,constantWord 0,inputWord 7,inputWord 8]]
    sends := #[#[constantWord 38,inputWord 0,inputWord 1,inputWord 3,inputWord 4,inputWord 2],
      #[constantWord 32,inputWord 0,inputWord 2,inputWord 2,constantWord 5,inputWord 3,
        constantWord 0,inputWord 4]] }

def codeLoadHashComplete : Except String NamedCircuit := do
  return {
    name := "code_load_hash_complete"
    circuit := ← lower (Array.replicate 10 64)
      (timestampGuard (scalarInput 4) (scalarInput 5))
    zeroOutputs := Array.range 64
    receives := #[#[constantWord 38] ++ laneInputs 0 5,
      #[constantWord 34,inputWord 0,inputWord 4,inputWord 5] ++ laneInputs 6 4]
    sends := #[codeReady (inputWord 0) (inputWord 1) (inputWord 5)
      (inputWord 2) (inputWord 3) (laneInputs 6 4)] }

def codeLoadingWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← codeEmptyAnchor,← codeLoadEmpty,← codeLoadStart false,
    ← codeLoadStart true,← codeLoadAfterCopy]
  for snapshot in [false,true] do
    for first in [true,false] do workers := workers.push (← codeScanWord snapshot first)
  return workers ++ #[← codeScanDone,← codeLoadHashComplete]

end ZkEvm.Circuit
