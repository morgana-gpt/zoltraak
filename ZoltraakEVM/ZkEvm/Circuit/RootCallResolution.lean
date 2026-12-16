import ZkEvm.Circuit.RootAdmission
import ZkEvm.Circuit.CallResolution

/-! Root CALL selection uses the full admitted gas, original-native
priority and at most one7702 hop. Warmth is authenticated as already one
from the transaction prelude; no CALL-opcode fee or warmth undo is added. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def rootCallIncoming (stage : RootEntryStage) : Array PortWord :=
  (rootEntryIncoming stage).set! 6 (constantWord 0)

def rootCallAdvance (stage : RootEntryStage) (clock : PortWord) : Array PortWord :=
  (rootEntryRecord stage clock).set! 6 (constantWord 0)

/-- Payload0…26 is91. Extras27…30 are recipient metadata,31…34 balance,
35…38 code properties,39…42 metadata/balance/properties/warm timestamps.
The original pending code/selection fields are zero; output fields come
only from authenticated resources, never those reserved private inputs. -/
def rootCallResolve : Except String NamedCircuit := do
  let clock := scalarInput 4
  let address := rootEntryAddress 9
  let value := callResolutionInputWord 12
  let metadata := callResolutionInputWord 27
  let balance := callResolutionInputWord 31
  let properties := callResolutionInputWord 35
  let native := callNativeTarget address
  let accountExists : BVExpr 1 := .extract 192 1 metadata
  let metadataEmpty := BVExpr.un .not (.bin (anyBit (.extract 0 64 metadata)) .or
    (anyBit (.extract 128 64 metadata)))
  let zeroValue := BVExpr.un .not (anyBit value)
  let balanceActive := BVExpr.bin zeroValue .and (.bin accountExists .and metadataEmpty)
  -- Only23-byte images can be7702 designations; other properties reads
  -- would add traffic without supplying any selection information.
  let propertiesActive := BVExpr.bin (.un .not native) .and
    (.un .not (anyBit (.bin (.extract 128 64 metadata) .xor (.const 23))))
  let delegated := BVExpr.bin propertiesActive .and (.extract 160 1 properties)
  let emptyTouch := BVExpr.bin (.bin balanceActive .and (.un .not (anyBit balance))) .or
    (.bin zeroValue .and (.bin native .and (.un .not accountExists)))
  let directCode := BVExpr.bin (.un .not native) .and (.un .not delegated)
  let codeAddress := BVExpr.bin address .xor (.bin (.replicate 160 delegated rfl) .and
    (.bin address .xor (.extract 0 160 properties)))
  let ordinary := [add64 clock (.const 1),zeroExtend native 63,
    zeroExtend propertiesActive 63,zeroExtend balanceActive 63,zeroExtend delegated 63,
    gated directCode (.extract 64 64 metadata),gated directCode (.extract 128 64 metadata),
    zeroExtend emptyTouch 63,.extract 0 64 codeAddress,.extract 64 64 codeAddress,
    zeroExtend (.extract 128 32 codeAddress) 32,
    scalarChoice delegated (.const RootEntryStage.callDelegate.code) (.const RootEntryStage.callEffects.code)]
  let guards := [carry clock,timestampGuard (scalarInput 39) clock,
    gated balanceActive (timestampGuard (scalarInput 40) clock),
    gated propertiesActive (timestampGuard (scalarInput 41) clock),
    timestampGuard (scalarInput 42) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let owner := laneInputs 9 3
  let zeros := Array.replicate 4 (constantWord 0)
  let account := fun key stamp value => kvPort (constantWord 16) owner (inputWord 2)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] stamp value
  let warm := fun stamp => kvPort (constantWord 14) owner (inputWord 2) zeros stamp
    #[constantWord 1,constantWord 0,constantWord 0,constantWord 0]
  let property := fun stamp => memory 7 (inputWord 28) (constantWord 0) stamp (laneInputs 35 4)
  let incoming := (List.range 7).foldl (fun packet i => packet.set! (21+i) (constantWord 0))
    (rootCallIncoming .callResolve)
  let outgoing := (rootCallAdvance .callEffects (outputWord 0)).set! 1 (outputWord 11)
    |>.set! 21 (outputWord 8) |>.set! 22 (outputWord 9) |>.set! 23 (outputWord 10)
    |>.set! 24 (outputWord 5) |>.set! 25 (outputWord 6) |>.set! 26 (outputWord 1)
    |>.set! 27 (outputWord 7)
  return {
    name := "root_call_resolve"
    circuit := ← lower (Array.replicate 43 64) expression
    receives := #[incoming,account 2 (inputWord 39) (laneInputs 27 4),
      account 0 (inputWord 40) (laneInputs 31 4),property (inputWord 41),warm (inputWord 42)]
    sends := #[outgoing,account 2 (inputWord 4) (laneInputs 27 4),
      account 0 (.select 3 (inputWord 4) (inputWord 40)) (laneInputs 31 4),
      property (.select 2 (inputWord 4) (inputWord 41)),warm (inputWord 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Payload0…26 is91 delegate-stage work. Extras27…30 selected metadata,
31 metadata timestamp,32 warm timestamp. A precompile designation selects
empty code; otherwise the selected account's code is used without another
property lookup, including self-delegation and designation chains. -/
def rootCallResolveDelegate : Except String NamedCircuit := do
  let clock := scalarInput 4
  let nativeDestination := callNativeTarget (rootEntryAddress 20)
  let metadataActive := BVExpr.un .not nativeDestination
  let ordinary := [add64 clock (.const 1),zeroExtend metadataActive 63,
    gated metadataActive (scalarInput 28),gated metadataActive (scalarInput 29)]
  let guards := [carry clock,gated metadataActive (timestampGuard (scalarInput 31) clock),
    timestampGuard (scalarInput 32) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  let owner := laneInputs 20 3
  let metadata := fun stamp => kvPort (constantWord 16) owner (inputWord 2)
    #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] stamp (laneInputs 27 4)
  let warm := fun stamp => kvPort (constantWord 14) owner (inputWord 2) zeros stamp
    #[constantWord 1,constantWord 0,constantWord 0,constantWord 0]
  let incoming := ((rootCallIncoming .callDelegate).set! 24 (constantWord 0))
    |>.set! 25 (constantWord 0) |>.set! 26 (constantWord 0)
  let outgoing := ((rootCallAdvance .callEffects (outputWord 0)).set! 24 (outputWord 2))
    |>.set! 25 (outputWord 3) |>.set! 26 (constantWord 0)
  return {
    name := "root_call_resolve_delegate"
    circuit := ← lower (Array.replicate 33 64) expression
    receives := #[incoming,metadata (inputWord 31),warm (inputWord 32)]
    sends := #[outgoing,metadata (.select 1 (inputWord 4) (inputWord 31)),warm (inputWord 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCallResolutionWorkers : Except String (Array NamedCircuit) := do
  return #[← rootCallResolve,← rootCallResolveDelegate]

end ZkEvm.Circuit
