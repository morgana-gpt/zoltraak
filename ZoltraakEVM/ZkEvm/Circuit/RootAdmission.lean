import ZkEvm.Circuit.RootSettlement

/-! Clean admitted-message setup. Public/owned message and environment
records precede message effects; the fresh journal starts at zero AFTER
transaction nonce/authorization/warm-set preparation. No root72 is minted
here. In particular a constructor cannot bypass deployment through16/72. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive RootEntryStage where
  | callResolve | callDelegate | callEffects | createSender | createAddress
  | createTarget | createInitcode | frameInit | launch | createCodeReady | catalogue | createBirth
  deriving DecidableEq

def RootEntryStage.code : RootEntryStage → Nat
  | .callResolve => 0 | .callDelegate => 1 | .callEffects => 2
  | .createSender => 3 | .createAddress => 4 | .createTarget => 5
  | .createInitcode => 6 | .frameInit => 7 | .launch => 8 | .createCodeReady => 9
  | .catalogue => 10 | .createBirth => 11

/-- Physical stage inputs0…26 are flag91's payload: stage,run,generation,
frame,clock,kind,caller3,target3,value4,gas,inputOwner,inputOffset,inputSize,
codeAddress3,codeHandle,codeSize,originalNative,emptyTouchCandidate. -/
def rootEntryRecord (stage : RootEntryStage) (clock : PortWord) : Array PortWord :=
  ((#[constantWord 91] ++ laneInputs 0 27).set! 1 (constantWord stage.code)).set! 5 clock

def rootEntryIncoming (stage : RootEntryStage) : Array PortWord :=
  rootEntryRecord stage (inputWord 4)

def rootEntryAddress (first : Nat) : BVExpr 160 :=
  .append (.extract 0 32 (scalarInput (first+2)))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl

def rootEntryAddressWord (first : Nat) : BVExpr 256 :=
  .append (.const (0 : BitVec 96)) (rootEntryAddress first) rfl

def rootEntryControl (dispatch clock pc gas : PortWord) : Array PortWord :=
  #[constantWord 2,dispatch,inputWord 1,clock,inputWord 3,inputWord 23,pc,gas,
    constantWord 0,inputWord 24,constantWord 0]

def rootEntryNativeControl (clock : PortWord) : Array PortWord :=
  #[constantWord 30,inputWord 1,inputWord 3,clock] ++ laneInputs 9 3 ++
    #[inputWord 16,constantWord 0,constantWord 0,constantWord 0]

/-- Inputs0…17 are message89's payload: run,generation,clock,kind,
caller3,target3,value4,gas,inputOwner,inputOffset,inputSize. Extras18…23
are global nextOwner,RAMlimit21,stackLimit11,frameFinalClock,journalLimit,
journalFinalClock. Input24 is the initial code-catalogue job count32;
input25 is the shared log-metadata limit35, including undone indices.
Kind0 is CALL;kind1 is CREATE and receives target0.
The admitted input view may have an arbitrary offset when empty. -/
def rootMessageBegin : Except String NamedCircuit := do
  let creation : BVExpr 1 := .extract 0 1 (scalarInput 3)
  let nonempty := anyBit (scalarInput 17)
  let target0 := gated (.un .not creation) (scalarInput 7)
  let target1 := gated (.un .not creation) (scalarInput 8)
  let targetTop := gated (.un .not creation) (zeroExtend (.extract 0 32 (scalarInput 9)) 32)
  let stackLimit : BVExpr 11 := .extract 0 11 (scalarInput 20)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 16) 1) .add
    (zeroExtend (scalarInput 17) 1)
  let ordinary := [zeroExtend creation 63,zeroExtend (.extract 0 32 (scalarInput 6)) 32,
    targetTop,zeroExtend (.extract 0 32 (scalarInput 14)) 32,
    add64 (scalarInput 18) (.const 1),zeroExtend (.extract 0 21 (scalarInput 19)) 43,
    zeroExtend stackLimit 53,gated nonempty (scalarInput 15),gated nonempty (scalarInput 16),
    zeroExtend (.extract 0 32 (scalarInput 24)) 32,target0,target1,
    zeroExtend (.extract 0 35 (scalarInput 25)) 29]
  let guards := [borrow (scalarInput 2) (.const 1),carry (scalarInput 18),
    zeroExtend (.un .not (anyBit (scalarInput 18))) 63,
    zeroExtend (unsignedLess (.const 1024) stackLimit) 63,
    borrow (scalarInput 21) (scalarInput 2),borrow (scalarInput 23) (scalarInput 2),
    gated nonempty (zeroExtend (.extract 64 1 endpoint) 63),
    gated creation (zeroExtend (unsignedLess (.const 49152) (scalarInput 17)) 63)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let caller := #[inputWord 4,inputWord 5,outputWord 1]
  let target := #[outputWord 10,outputWord 11,outputWord 2]
  let message := #[constantWord 89,inputWord 0,inputWord 1,inputWord 2,outputWord 0] ++
    caller ++ target ++ laneInputs 10 4 ++
    #[outputWord 3,inputWord 15,inputWord 16,inputWord 17]
  let pending := #[constantWord 91,constantWord RootEntryStage.catalogue.code,inputWord 0,inputWord 1,inputWord 18,
    inputWord 2,outputWord 0] ++ caller ++ target ++ laneInputs 10 4 ++
    #[outputWord 3,outputWord 7,outputWord 8,inputWord 17] ++ Array.replicate 7 (constantWord 0)
  let demand := fun space limit => #[constantWord 5,constantWord space,inputWord 0,
    inputWord 18,limit,inputWord 21]
  return {
    name := "root_message_begin"
    circuit := ← lower (Array.replicate 26 64) expression
    receives := #[message,#[constantWord 27,inputWord 18]]
    sends := #[pending,#[constantWord 27,outputWord 4],#[constantWord 21,inputWord 0,constantWord 0,constantWord 0],
      demand 0 (outputWord 5),demand 3 (outputWord 6),demand 4 (constantWord 0x105),
      #[constantWord 24,inputWord 0,inputWord 22,inputWord 23],
      #[constantWord 94,constantWord 0,inputWord 0,inputWord 18,inputWord 2,outputWord 9] ++
        Array.replicate 6 (constantWord 0),
      #[constantWord 5,constantWord 21,inputWord 0,inputWord 0,outputWord 12,inputWord 21],
      kvPort (constantWord 17) #[inputWord 0,constantWord 0,constantWord 0]
        (constantWord 0) (Array.replicate 4 (constantWord 0)) (constantWord 0)
        (Array.replicate 4 (constantWord 0))]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootEnvironmentKeys : Array Nat :=
  #[0x32,0x3a,0x41,0x42,0x43,0x44,0x45,0x46,0x48,0x4a,0x49]

/-- Inputs0…44 are environment90's payload:run then eleven EVM words
in rootEnvironmentKeys order. Inputs45…55 are their promised final stamps.
The input90 record is an authenticated admission input, not a free hint. -/
def rootEnvironmentDeclare : Except String NamedCircuit := do
  let mut sends := #[]
  let mut receives := #[#[constantWord 90] ++ laneInputs 0 45]
  for i in [:11] do
    let record := fun stamp => memory 6 (inputWord 0) (constantWord rootEnvironmentKeys[i]!) stamp
      (laneInputs (1+4*i) 4)
    sends := sends.push (record (constantWord 0))
    receives := receives.push (record (inputWord (45+i)))
  return {
    name := "root_environment_declare"
    circuit := ← lower (Array.replicate 56 64) (scalarInput 0)
    receives
    sends }

def rootAdmissionWorkers : Except String (Array NamedCircuit) := do
  return #[← rootMessageBegin,← rootEnvironmentDeclare]

end ZkEvm.Circuit
