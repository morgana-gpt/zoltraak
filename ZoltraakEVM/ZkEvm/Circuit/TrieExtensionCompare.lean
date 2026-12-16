import ZkEvm.Circuit.TrieWork

/-! Close equal zero-key extension frontiers only after their actual shared
child has parsed as a branch. Typed reference histories bind the child to
both original parent views; no parser summary or work is synthesized. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Common zero-key context0…10 is run,role,owner3,generation,depth,prefix4.
Shared inputs11…24 are parentUID,length,path4,ticket,childView,size,clock,
claim4. Distinct inserts the second parentUID at12, shifting the rest by1.
Hash claims are EVM digest limbs; inline claims are literal LE carriers. -/
def trieExtensionCompare (shared buffer : Bool) : Except String NamedCircuit := do
  let lengthIndex := if shared then 12 else 13
  let ticketIndex := lengthIndex+5
  let role : BVExpr 2 := .extract 0 2 (scalarInput 1)
  let ownerTop : BVExpr 32 := .extract 0 32 (scalarInput 4)
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let length : BVExpr 7 := .extract 0 7 (scalarInput lengthIndex)
  let size : BVExpr 10 := .extract 0 10 (scalarInput (ticketIndex+2))
  let childDepth := BVExpr.bin (zeroExtend depth 1) .add (zeroExtend length 1)
  let ordinary := [zeroExtend role 62,zeroExtend ownerTop 32,zeroExtend depth 57,
    zeroExtend length 57,zeroExtend size 54] ++ (List.range 4).map (fun limb =>
      if buffer then scalarInput (ticketIndex+4+limb)
      else nodeHashByteSwap (scalarInput (ticketIndex+7-limb)))
  let guards := [zeroExtend (unsignedLess (.const 2) role) 63,
    zeroExtend (.un .not (unsignedLess childDepth (.const 64))) 63] ++
    (if buffer then [zeroExtend (unsignedLess size (.const 32)) 63] else []) ++
    (if shared then [] else
      [zeroExtend (.un .not (anyBit (.bin (scalarInput 11) .xor (scalarInput 12)))) 63])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := #[inputWord 0,outputWord 0,inputWord 2,inputWord 3,outputWord 1,
    inputWord 5,outputWord 2] ++ laneInputs 7 4 ++ Array.replicate 9 (constantWord 0)
  let cursor := fun parent =>
    #[constantWord 4,inputWord parent,outputWord 3,constantWord 0] ++
      laneInputs (lengthIndex+1) 4
  let history := fun parent stamp =>
    #[constantWord 78,inputWord parent,constantWord 0,constantWord stamp,
      constantWord (if buffer then 1 else 2),if buffer then constantWord 0 else outputWord 4] ++
      laneOutputs 5 4
  let parents := if shared then [11] else [11,12]
  let request := if buffer then
    #[constantWord 12,inputWord 0,inputWord ticketIndex] ++ laneOutputs 5 4
    else #[constantWord 75,inputWord 0,inputWord ticketIndex,outputWord 4] ++ laneOutputs 5 4
  let summary := #[constantWord 76,inputWord 0,inputWord ticketIndex,
    inputWord (ticketIndex+1),outputWord 4,inputWord (ticketIndex+3),
    constantWord (if buffer then 0 else 1),constantWord 1] ++
    Array.replicate 7 (constantWord 0) ++ laneInputs (ticketIndex+4) 4
  return {
    name := s!"trie_extension_compare_{if shared then "shared" else "distinct"}_{if buffer then "hash" else "inline"}"
    circuit := ← lower (Array.replicate (if shared then 25 else 26) 64) expression
    receives := #[trieWorkMessage context (cursor 11) (cursor (if shared then 11 else 12)),summary] ++
      (parents.map (fun parent => history parent 0)).toArray
    sends := #[request] ++ (parents.map (fun parent => history parent 1)).toArray
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieExtensionCompareWorkers : Except String (Array NamedCircuit) := do
  return #[← trieExtensionCompare true true,← trieExtensionCompare false true,
    ← trieExtensionCompare true false,← trieExtensionCompare false false]

end ZkEvm.Circuit
