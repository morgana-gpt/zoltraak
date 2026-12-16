import ZkEvm.Circuit.TrieWork

/-! Open one opaque side of paired work and resolve exhausted extensions.
The opposite cursor and work context remain matched fields. Reference78
reads are inline; opening consumes the actual claim-bearing parser summary. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Context0–19, opposite cursor20–27, ticket28, view29, size30, clock31,
kind32, HP length33, HP path34–37, value offset38/length39, claim40–43,
selected requirement44. The other side has no duplicate requirement hint. -/
def trieSideOpen (oldSide buffer : Bool) : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let size : BVExpr 10 := .extract 0 10 (scalarInput 30)
  let kind : BVExpr 2 := .extract 0 2 (scalarInput 32)
  let pathLength : BVExpr 7 := .extract 0 7 (scalarInput 33)
  let requirement : BVExpr 2 := if buffer then .extract 0 2 (scalarInput 44)
    else zeroExtend (.extract 0 1 (scalarInput 44)) 1
  let nonempty := anyBit kind
  let branch := BVExpr.bin (.extract 0 1 kind) .and (.un .not (.extract 1 1 kind))
  let extension := BVExpr.bin (.extract 1 1 kind) .and (.un .not (.extract 0 1 kind))
  let leaf := BVExpr.bin (.extract 0 1 kind) .and (.extract 1 1 kind)
  let remainingDepth := rippleSubtract (.const 64) depth
  let openedKind : BVExpr 3 := .bin (.bin (zeroExtend kind 1) .add (.const 2)) .and
    (.replicate 3 nonempty rfl)
  let payload := (List.range 4).map fun limb =>
    if buffer then scalarInput (40+limb) else nodeHashByteSwap (scalarInput (43-limb))
  let ordinary := [zeroExtend size 54,zeroExtend depth 57,zeroExtend kind 62,
    zeroExtend pathLength 57,zeroExtend requirement 62,zeroExtend openedKind 61,
    zeroExtend nonempty 63] ++ payload
  let guards := [zeroExtend (unsignedLess (.const 64) depth) 63,
    zeroExtend (.bin branch .and (.un .not (unsignedLess depth (.const 64)))) 63,
    zeroExtend (.bin extension .and (.un .not (unsignedLess pathLength remainingDepth))) 63,
    zeroExtend (.bin leaf .and (anyBit (.bin pathLength .xor remainingDepth))) 63,
    zeroExtend (.bin (.extract 0 1 requirement) .and (.un .not branch)) 63] ++
    (if buffer then [zeroExtend (.bin (.un .not (.extract 1 1 requirement)) .and
      (unsignedLess size (.const 32))) 63] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := trieWorkContext (outputWord 1) (laneInputs 7 4)
    (inputWord 11) (laneInputs 12 4) (laneInputs 16 4)
  let opaqueCursor := #[constantWord (if buffer then 1 else 2),constantWord 0,
    if buffer then constantWord 0 else outputWord 0,outputWord 4] ++ laneOutputs 7 4
  let other := laneInputs 20 8
  let opened := #[outputWord 5,.select 6 (inputWord 29) (constantWord 0),
    outputWord 3,constantWord 0] ++ laneInputs 34 4
  let request := if buffer then #[constantWord 12,inputWord 0,inputWord 28] ++ laneOutputs 7 4
    else #[constantWord 75,inputWord 0,inputWord 28,outputWord 0] ++ laneOutputs 7 4
  let summary := #[constantWord 76,inputWord 0,inputWord 28,inputWord 29,outputWord 0,
    inputWord 31,constantWord (if buffer then 0 else 1),outputWord 2,outputWord 3] ++
    laneInputs 34 6 ++ laneInputs 40 4
  return {
    name := s!"trie_side_open_{if oldSide then "old" else "new"}_{if buffer then "hash" else "inline"}"
    circuit := ← lower (Array.replicate 45 64) expression
    receives := #[trieWorkMessage context (if oldSide then opaqueCursor else other)
      (if oldSide then other else opaqueCursor),summary]
    sends := #[request,trieWorkMessage context (if oldSide then opened else other)
      (if oldSide then other else opened)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

inductive TrieExtensionExhaustSide where
  | oldSide | newSide | shared
  deriving DecidableEq

/-- One-sided inputs: context0–19,other20–27,view28,ref kind29,size30,
payload31–34. Shared inputs: context0–19,view20,ref kind21,size22,payload23–26.
The incoming exhausted extension has literal zero length,requirement and path. -/
def trieExtensionExhaust (side : TrieExtensionExhaustSide) : Except String NamedCircuit := do
  let shared := side == .shared
  let view := if shared then 20 else 28
  let referenceKind : BVExpr 2 := .extract 0 2 (scalarInput (view+1))
  let invalid := BVExpr.un .not
    (.bin (.extract 0 1 referenceKind) .xor (.extract 1 1 referenceKind))
  let ⟨_,expression⟩ := packWords [zeroExtend referenceKind 62,zeroExtend invalid 63]
  let context := laneInputs 0 20
  let exhausted := #[constantWord 4,inputWord view,constantWord 0,constantWord 0] ++
    Array.replicate 4 (constantWord 0)
  let child := #[outputWord 0,constantWord 0,inputWord (view+2),constantWord 1] ++ laneInputs (view+3) 4
  let other := if shared then exhausted else laneInputs 20 8
  let reference := fun stamp => #[constantWord 78,inputWord view,constantWord 0,stamp,
    outputWord 0,inputWord (view+2)] ++ laneInputs (view+3) 4
  return {
    name := s!"trie_extension_exhaust_{if shared then "shared" else if side == .oldSide then "old" else "new"}"
    circuit := ← lower (Array.replicate (if shared then 27 else 35) 64) expression
    zeroOutputs := Array.range 64 |>.map (· + 64)
    receives := #[trieWorkMessage context (if side == .newSide then other else exhausted)
      (if side == .oldSide then other else exhausted),reference (constantWord 0)]
    sends := #[trieWorkMessage context (if side == .newSide then other else child)
      (if side == .oldSide then other else child),reference (constantWord 1)] }

def trieSideOpenWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for oldSide in [true,false] do
    for buffer in [true,false] do workers := workers.push (← trieSideOpen oldSide buffer)
  for side in [TrieExtensionExhaustSide.oldSide,.newSide,.shared] do
    workers := workers.push (← trieExtensionExhaust side)
  return workers

end ZkEvm.Circuit
