import ZkEvm.Circuit.RootSettlement
import ZkEvm.Circuit.KeccakSlices

/-! Bind an owned settled result and its committed log prefix to semantic
public claims. The enclosing verifier fixes95/96 independently. Readonly
RAM/input/metadata histories close through their actual declarations later. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def rootPublicEmptyHash : Array PortWord :=
  (Array.range 4).map fun limb => constantWord
    ((0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470 / 2^(64*limb)) % 2^64)

def rootPublicClaim (run status gas refund size : PortWord)
    (digest : Array PortWord) (count : PortWord) : Array PortWord :=
  #[constantWord 95,run,status,gas,refund,size] ++ digest ++ #[count]

def rootPublicLoop (run frame clock status gas refund size : PortWord)
    (digest : Array PortWord) (count index : PortWord) : Array PortWord :=
  #[constantWord 98,run,frame,clock,status,gas,refund,size] ++ digest ++ #[count,index]

def rootPublicEvent (run index : PortWord) (address : Array PortWord)
    (topicsCount : PortWord) (topics : Array PortWord) (size : PortWord)
    (digest : Array PortWord) : Array PortWord :=
  #[constantWord 96,run,index] ++ address ++ #[topicsCount] ++ topics ++ #[size] ++ digest

/-- Inputs0…9 are settled88 without its flag.10/11 are the final count
timestamp/value. Count17 is retired, not returned for further execution. -/
def rootPublicOutputBegin (empty : Bool) : Except String NamedCircuit := do
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let space : BVExpr 64 := .shiftLeft
    (zeroExtend (.extract 1 1 (scalarInput 5)) 63) (.const (1 : BitVec 8))
  let ordinary := [zeroExtend count 32,space]
  let guards := [timestampGuard (scalarInput 10) (scalarInput 2),
    if empty then scalarInput 8 else zeroExtend (.un .not (anyBit (scalarInput 8))) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let sourceSpace := if empty then inputWord 5 else outputWord 1
  return {
    name := if empty then "root_public_output_empty" else "root_public_output_begin"
    circuit := ← lower (Array.replicate 12 64) expression
    receives := #[rootSettledResult (inputWord 0) (inputWord 1) (inputWord 2)
      (inputWord 3) (inputWord 4) sourceSpace (inputWord 6) (inputWord 7)
      (inputWord 8) (inputWord 9),
      kvPort (constantWord 17) #[inputWord 0,constantWord 0,constantWord 0]
        (constantWord 0) (Array.replicate 4 (constantWord 0)) (inputWord 10)
        #[outputWord 0,constantWord 0,constantWord 0,constantWord 0]]
    sends := if empty then #[rootPublicLoop (inputWord 0) (inputWord 1) (inputWord 2)
      (inputWord 3) (inputWord 4) (inputWord 9) (inputWord 8) rootPublicEmptyHash
      (outputWord 0) (constantWord 0)]
      else #[#[constantWord 32,inputWord 0,inputWord 2,inputWord 2,sourceSpace,
          inputWord 6,inputWord 7,inputWord 8],
        #[constantWord 97,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,
          inputWord 9,inputWord 8,outputWord 0,sourceSpace,inputWord 6]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…9 are pending97;10 is completion clock,11…14 EVM digest4.
The receive binds the original source namespace and owner as well as ticket. -/
def rootPublicOutputComplete : Except String NamedCircuit := do
  let ⟨_,expression⟩ := packWords [timestampGuard (scalarInput 2) (scalarInput 10)]
  return {
    name := "root_public_output_complete"
    circuit := ← lower (Array.replicate 15 64) expression
    receives := #[#[constantWord 97] ++ laneInputs 0 10,
      #[constantWord 34,inputWord 0,inputWord 2,inputWord 10] ++ laneInputs 11 4 ++
        #[inputWord 8,inputWord 9]]
    sends := #[rootPublicLoop (inputWord 0) (inputWord 1) (inputWord 10)
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (laneInputs 11 4)
      (inputWord 7) (constantWord 0)]
    zeroOutputs := Array.range 64 }

/-- Inputs0…12 are loop98.13 is the coupled metadata timestamp;
14…16 address3,17 snapshot owner,18 byte length,19 topic count,
20…35 four EVM topic words. Owned LOG metadata and the canonical public96
boundary both supply unused topics as zero; repeating four whole-word masks
here would add1024 rows without strengthening that composition. -/
def rootPublicLogBegin (empty : Bool) : Except String NamedCircuit := do
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let index : BVExpr 32 := .extract 0 32 (scalarInput 12)
  let nextIndex : BVExpr 32 := .bin index .add (.const 1)
  let topics : BVExpr 3 := .extract 0 3 (scalarInput 19)
  let length : BVExpr 26 := if empty then .const 0 else .extract 0 26 (scalarInput 18)
  let sixIndex : BVExpr 35 := .bin
    (.shiftLeft (zeroExtend index 3) (.const (1 : BitVec 8))) .add
    (.shiftLeft (zeroExtend index 3) (.const (2 : BitVec 8)))
  let ordinary := [add64 (scalarInput 2) (.const 1),zeroExtend nextIndex 32,
    zeroExtend count 32,zeroExtend index 32,
    zeroExtend (.extract 0 32 (scalarInput 16)) 32,zeroExtend length 38,
    zeroExtend topics 61] ++
    (List.range 6).map (fun cell => zeroExtend (.bin sixIndex .add (.const (.ofNat 35 cell))) 29)
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 13) (scalarInput 2),
    zeroExtend (.un .not (unsignedLess index count)) 63,
    zeroExtend (unsignedLess (.const 4 : BVExpr 3) topics) 63] ++
    (if empty then [] else [zeroExtend (.un .not (anyBit length)) 63,
      zeroExtend (.un .not (anyBit (scalarInput 17))) 63])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let address := #[inputWord 14,inputWord 15,outputWord 4]
  let canonicalTopics := laneInputs 20 16
  let mut receives := #[rootPublicLoop (inputWord 0) (inputWord 1) (inputWord 2)
    (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (laneInputs 7 4)
    (outputWord 2) (outputWord 3)]
  let mut sends := if empty then #[rootPublicEvent (inputWord 0) (outputWord 3)
      address (outputWord 6) canonicalTopics (constantWord 0) rootPublicEmptyHash,
    rootPublicLoop (inputWord 0) (inputWord 1) (outputWord 0) (inputWord 3)
      (inputWord 4) (inputWord 5) (inputWord 6) (laneInputs 7 4) (outputWord 2) (outputWord 1)]
    else #[#[constantWord 32,inputWord 0,outputWord 0,outputWord 0,constantWord 0,
        inputWord 17,constantWord 0,outputWord 5],
      #[constantWord 99,inputWord 0,inputWord 1,outputWord 0,inputWord 3,inputWord 4,
        inputWord 5,inputWord 6] ++ laneInputs 7 4 ++ #[outputWord 2,outputWord 3] ++
        address ++ #[outputWord 6] ++ canonicalTopics ++ #[outputWord 5,inputWord 17]]
  for cell in [:6] do
    let value := if cell == 0 then address ++ #[constantWord 0]
      else if cell == 1 then #[inputWord 17,outputWord 5,outputWord 6,constantWord 0]
      else canonicalTopics.extract (4*(cell-2)) (4*(cell-1))
    receives := receives.push (memory 21 (inputWord 0) (outputWord (7+cell)) (inputWord 13) value)
    sends := sends.push (memory 21 (inputWord 0) (outputWord (7+cell)) (inputWord 2) value)
  return {
    name := if empty then "root_public_log_empty" else "root_public_log_begin"
    circuit := ← lower (Array.replicate 36 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…34 are pending99;35 completion clock;36…39 EVM digest4. -/
def rootPublicLogComplete : Except String NamedCircuit := do
  let ordinary := [zeroExtend (.bin (.extract 0 32 (scalarInput 12)) .add (.const 1)) 32]
  let guards := [timestampGuard (scalarInput 2) (scalarInput 35)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "root_public_log_complete"
    circuit := ← lower (Array.replicate 40 64) expression
    receives := #[#[constantWord 99] ++ laneInputs 0 35,
      #[constantWord 34,inputWord 0,inputWord 2,inputWord 35] ++ laneInputs 36 4 ++
        #[constantWord 0,inputWord 34]]
    sends := #[rootPublicEvent (inputWord 0) (inputWord 12) (laneInputs 13 3)
      (inputWord 16) (laneInputs 17 16) (inputWord 33) (laneInputs 36 4),
      rootPublicLoop (inputWord 0) (inputWord 1) (inputWord 35) (inputWord 3)
        (inputWord 4) (inputWord 5) (inputWord 6) (laneInputs 7 4) (inputWord 11) (outputWord 0)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- The summary is public only after every event has completed. Inputs are
the thirteen loop fields; no private cursor survives this final consumer. -/
def rootPublicFinish : Except String NamedCircuit := do
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let index : BVExpr 32 := .extract 0 32 (scalarInput 12)
  let ordinary := [zeroExtend count 32,zeroExtend index 32]
  let guards := [zeroExtend (.bin count .xor index) 32]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "root_public_finish"
    circuit := ← lower (Array.replicate 13 64) expression
    receives := #[rootPublicLoop (inputWord 0) (inputWord 1) (inputWord 2) (inputWord 3)
      (inputWord 4) (inputWord 5) (inputWord 6) (laneInputs 7 4) (outputWord 0) (outputWord 1)]
    sends := #[rootPublicClaim (inputWord 0) (inputWord 3) (inputWord 4) (inputWord 5)
      (inputWord 6) (laneInputs 7 4) (outputWord 0)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootPublicWorkers : Except String (Array NamedCircuit) := do
  return #[← rootPublicOutputBegin true,← rootPublicOutputBegin false,
    ← rootPublicOutputComplete,← rootPublicLogBegin true,← rootPublicLogBegin false,
    ← rootPublicLogComplete,← rootPublicFinish]

end ZkEvm.Circuit
