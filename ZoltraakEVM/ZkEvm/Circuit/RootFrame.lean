import ZkEvm.Circuit.RootCallEffects

/-! Fresh root cold fields and execution launch. CALL alone creates72;
CREATE creates92 and the constructor completion owns result71 directly. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Zero/default cold fields remain the genuine fresh scratch values.
CALL writes ADDRESS,CALLER,CALLVALUE,CALLDATASIZE,descriptor100,context102;
CREATE writes only ADDRESS,CALLER,CALLVALUE,context102. -/
def rootFrameInitialize (creation : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 4
  let context : BVExpr 256 := .append (.const (0 : BitVec 32))
    (.append (scalarInput 2) (rootEntryAddress 9) rfl) rfl
  let ordinary := [add64 clock (.const 1)] ++ wordLimbs context
  let guards := [carry clock,borrow clock (.const 1)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let kind := constantWord (if creation then 1 else 0)
  let incoming := (rootEntryIncoming .frameInit).set! 6 kind |>.set! 27 (constantWord 0)
  let outgoing := (rootEntryRecord .launch (outputWord 0)).set! 6 kind |>.set! 27 (constantWord 0)
  let zero := Array.replicate 4 (constantWord 0)
  let mut receives := #[incoming]
  let mut sends := #[outgoing,
    if creation then #[constantWord 92,inputWord 1,inputWord 2,inputWord 3] ++ laneInputs 9 3
    else #[constantWord 72,inputWord 1,inputWord 3]]
  let fields := #[(0x30,laneInputs 9 3 ++ #[constantWord 0]),
    (0x33,laneInputs 6 3 ++ #[constantWord 0]),(0x34,laneInputs 12 4),(0x102,laneOutputs 1 4)] ++
    (if creation then #[] else #[(0x36,#[inputWord 19,constantWord 0,constantWord 0,constantWord 0]),
      (0x100,#[inputWord 17,inputWord 18,inputWord 19,constantWord 2])])
  for (key,value) in fields do
    receives := receives.push (memory 4 (inputWord 3) (constantWord key) (constantWord 0) zero)
    sends := sends.push (memory 4 (inputWord 3) (constantWord key) (inputWord 4) value)
  return {
    name := if creation then "root_frame_create" else "root_frame_call"
    circuit := ← lower (Array.replicate 27 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootLaunchEmpty : Except String NamedCircuit := do
  return {
    name := "root_launch_empty"
    circuit := ← lower (Array.replicate 27 64) (scalarInput 4)
    receives := #[(rootEntryIncoming .launch).set! 24 (constantWord 0)
      |>.set! 25 (constantWord 0) |>.set! 26 (constantWord 0)]
    sends := #[#[constantWord 16,inputWord 1,inputWord 3,inputWord 4,constantWord 0,
      inputWord 16,constantWord 0,constantWord 0,constantWord 0]] }

def rootLaunchNative : Except String NamedCircuit := do
  return {
    name := "root_launch_native"
    circuit := ← lower (Array.replicate 27 64) (scalarInput 4)
    receives := #[(rootEntryIncoming .launch).set! 6 (constantWord 0)
      |>.set! 24 (constantWord 0) |>.set! 25 (constantWord 0) |>.set! 26 (constantWord 1)]
    sends := #[rootEntryNativeControl (inputWord 4)] }

/-- Extras27..30 are the actual first raw ROM word,31 its prior stamp.
The fetched byte is the dispatch tag; undefined bytes enter shared fault. -/
def rootLaunchCode : Except String NamedCircuit := do
  let clock := scalarInput 4
  let fetched := instructionByte (callResolutionInputWord 27) (.const 0)
  let defined := opcodeDefined fetched
  let ordinary := [add64 clock (.const 1),scalarChoice defined fetched (.const 65536),
    gated defined (scalarInput 16)]
  let guards := [carry clock,timestampGuard (scalarInput 31) clock,
    zeroExtend (.un .not (anyBit (scalarInput 24))) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let raw := fun stamp => memory 5 (inputWord 23) (constantWord 0) stamp (laneInputs 27 4)
  return {
    name := "root_launch_code"
    circuit := ← lower (Array.replicate 32 64) expression
    receives := #[(rootEntryIncoming .launch).set! 26 (constantWord 0),raw (inputWord 31)]
    sends := #[rootEntryControl (outputWord 1) (outputWord 0) (constantWord 1) (outputWord 2),raw (inputWord 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootFrameWorkers : Except String (Array NamedCircuit) := do
  return #[← rootFrameInitialize false,← rootFrameInitialize true,
    ← rootLaunchEmpty,← rootLaunchNative,← rootLaunchCode]

end ZkEvm.Circuit
