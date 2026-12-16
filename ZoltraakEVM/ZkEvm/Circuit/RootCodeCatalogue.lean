import ZkEvm.Circuit.RootAdmission

/-! A finite initial-code catalogue consumes every linear40 completion
before message entry. Jobs use their actual request clocks as tickets;
each positive job advances that clock, separating later constructor jobs. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Flag94 has stage,run,frame,clock,remaining32,expectedHandle,size,hash4.
Stage0 has zero expected fields;stage1 waits for the exact matching40. -/
def rootCatalogueCursor (stage run frame clock remaining handle size : PortWord)
    (digest : Array PortWord) : Array PortWord :=
  #[constantWord 94,stage,run,frame,clock,remaining,handle,size] ++ digest

/-- Inputs0…10 mirror94's payload. Initial expected fields are unused.
Inputs11…16 supply the next handle,size,digest4 claim, bound by actual40.
Only nonempty initial images have jobs; empty code has no manifest job. -/
def rootCatalogueRequest : Except String NamedCircuit := do
  let remaining : BVExpr 32 := .extract 0 32 (scalarInput 4)
  let ordinary := [zeroExtend remaining 32]
  let guards := [zeroExtend (.un .not (anyBit remaining)) 63,
    zeroExtend (.un .not (anyBit (scalarInput 11))) 63,
    zeroExtend (.un .not (anyBit (scalarInput 12))) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  return {
    name := "root_catalogue_request"
    circuit := ← lower (Array.replicate 17 64) expression
    receives := #[rootCatalogueCursor (constantWord 0) (inputWord 1) (inputWord 2)
      (inputWord 3) (outputWord 0) (constantWord 0) (constantWord 0) zeros]
    sends := #[rootCatalogueCursor (constantWord 1) (inputWord 1) (inputWord 2)
      (inputWord 3) (outputWord 0) (inputWord 11) (inputWord 12) (laneInputs 13 4),
      #[constantWord 36,inputWord 1,inputWord 3,inputWord 3,inputWord 12,
        constantWord 0,constantWord 0,constantWord 0]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…10 are pending94's payload;11 is actual40.endClock.
Strict positive-size completion progress prevents initial/runtime ticket
swaps even when job identifiers are numerical opcode clocks. -/
def rootCatalogueJoin : Except String NamedCircuit := do
  let remaining : BVExpr 32 := .extract 0 32 (scalarInput 4)
  let ordinary := [zeroExtend remaining 32,zeroExtend (rippleSubtract remaining (.const 1)) 32]
  let guards := [zeroExtend (.un .not (anyBit remaining)) 63,
    timestampGuard (scalarInput 3) (scalarInput 11)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "root_catalogue_join"
    circuit := ← lower (Array.replicate 12 64) expression
    receives := #[rootCatalogueCursor (constantWord 1) (inputWord 1) (inputWord 2)
      (inputWord 3) (outputWord 0) (inputWord 5) (inputWord 6) (laneInputs 7 4),
      #[constantWord 40,inputWord 1,inputWord 3,inputWord 11,inputWord 5,inputWord 6] ++ laneInputs 7 4]
    sends := #[rootCatalogueCursor (constantWord 0) (inputWord 1) (inputWord 2)
      (inputWord 11) (outputWord 1) (constantWord 0) (constantWord 0)
      (Array.replicate 4 (constantWord 0))]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…26 are91 catalogue work;27 is94's completed catalogue clock.
The message cannot resolve/launch until every initial image40 has joined. -/
def rootCatalogueFinish : Except String NamedCircuit := do
  let creation : BVExpr 1 := .extract 0 1 (scalarInput 5)
  let ordinary := [gated creation (.const RootEntryStage.createSender.code)]
  let guards := [borrow (scalarInput 27) (scalarInput 4)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "root_catalogue_finish"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[rootEntryIncoming .catalogue,
      rootCatalogueCursor (constantWord 0) (inputWord 1) (inputWord 3) (inputWord 27)
        (constantWord 0) (constantWord 0) (constantWord 0) (Array.replicate 4 (constantWord 0))]
    sends := #[(rootEntryRecord .callResolve (inputWord 27)).set! 1 (outputWord 0)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCodeCatalogueWorkers : Except String (Array NamedCircuit) := do
  return #[← rootCatalogueRequest,← rootCatalogueJoin,← rootCatalogueFinish]

end ZkEvm.Circuit
