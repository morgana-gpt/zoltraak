import ZkEvm.Circuit.TrieWork

/-! Open equal opaque references once for both sides of paired work. The
worker emits the actual hash/inline parser request and consumes its full
claim-bearing summary. A reused ticket cannot change the authenticated node. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Inputs0…19 are the work context;20 ticket;21 fresh view;22 size;
23 parser clock;24 node kind;25 HP length;26…29 HP path;30 value offset;
31 value length;32…35 parser claim;36/37 old/new opening requirements.
Hash requirements have expected-branch and root-reference bits. Inline
requirements have only the expected-branch bit. -/
def trieSharedOpen (buffer : Bool) : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let size : BVExpr 10 := .extract 0 10 (scalarInput 22)
  let kind : BVExpr 2 := .extract 0 2 (scalarInput 24)
  let pathLength : BVExpr 7 := .extract 0 7 (scalarInput 25)
  let oldRequirement : BVExpr 2 := if buffer then .extract 0 2 (scalarInput 36)
    else zeroExtend (.extract 0 1 (scalarInput 36)) 1
  let newRequirement : BVExpr 2 := if buffer then .extract 0 2 (scalarInput 37)
    else zeroExtend (.extract 0 1 (scalarInput 37)) 1
  let nonempty := anyBit kind
  let branch := BVExpr.bin (.extract 0 1 kind) .and (.un .not (.extract 1 1 kind))
  let extension := BVExpr.bin (.extract 1 1 kind) .and (.un .not (.extract 0 1 kind))
  let leaf := BVExpr.bin (.extract 0 1 kind) .and (.extract 1 1 kind)
  let remainingDepth := rippleSubtract (.const 64) depth
  let openedKind : BVExpr 3 := .bin (.bin (zeroExtend kind 1) .add (.const 2)) .and
    (.replicate 3 nonempty rfl)
  let expectedBranch := BVExpr.bin (.extract 0 1 oldRequirement) .or
    (.extract 0 1 newRequirement)
  let payload := (List.range 4).map fun limb =>
    if buffer then scalarInput (32+limb) else nodeHashByteSwap (scalarInput (35-limb))
  let ordinary := [zeroExtend size 54,zeroExtend depth 57,zeroExtend kind 62,
    zeroExtend pathLength 57,zeroExtend oldRequirement 62,zeroExtend newRequirement 62,
    zeroExtend openedKind 61,zeroExtend nonempty 63] ++ payload
  let guards := [zeroExtend (unsignedLess (.const 64) depth) 63,
    zeroExtend (.bin branch .and (.un .not (unsignedLess depth (.const 64)))) 63,
    zeroExtend (.bin extension .and (.un .not (unsignedLess pathLength remainingDepth))) 63,
    zeroExtend (.bin leaf .and (anyBit (.bin pathLength .xor remainingDepth))) 63,
    zeroExtend (.bin expectedBranch .and (.un .not branch)) 63] ++
    (if buffer then
      [zeroExtend (.bin (.un .not (.bin (.extract 1 1 oldRequirement) .and
        (.extract 1 1 newRequirement))) .and (unsignedLess size (.const 32))) 63]
    else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := trieWorkContext (outputWord 1) (laneInputs 7 4)
    (inputWord 11) (laneInputs 12 4) (laneInputs 16 4)
  let oldCursor := #[constantWord (if buffer then 1 else 2),constantWord 0,
    if buffer then constantWord 0 else outputWord 0,outputWord 4] ++ laneOutputs 8 4
  let newCursor := #[constantWord (if buffer then 1 else 2),constantWord 0,
    if buffer then constantWord 0 else outputWord 0,outputWord 5] ++ laneOutputs 8 4
  let openedCursor := #[outputWord 6,.select 7 (inputWord 21) (constantWord 0),
    outputWord 3,constantWord 0] ++ laneInputs 26 4
  let request := if buffer then
    #[constantWord 12,inputWord 0,inputWord 20] ++ laneOutputs 8 4
    else #[constantWord 75,inputWord 0,inputWord 20,outputWord 0] ++ laneOutputs 8 4
  let summary := #[constantWord 76,inputWord 0,inputWord 20,inputWord 21,outputWord 0,
    inputWord 23,constantWord (if buffer then 0 else 1),outputWord 2,outputWord 3] ++
    laneInputs 26 6 ++ laneInputs 32 4
  return {
    name := if buffer then "trie_shared_open_hash" else "trie_shared_open_inline"
    circuit := ← lower (Array.replicate 38 64) expression
    receives := #[trieWorkMessage context oldCursor newCursor,summary]
    sends := #[request,trieWorkMessage context openedCursor openedCursor]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieSharedOpenWorkers : Except String (Array NamedCircuit) := do
  return #[← trieSharedOpen true,← trieSharedOpen false]

end ZkEvm.Circuit
