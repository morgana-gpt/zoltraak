import ZkEvm.Circuit.NodeHash

/-! Open an inline short-list reference without memory materialization.
The claim carried into the node parser is the literal little-endian word. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Scalars: run,ticket,global next owner,inline size,four EVM payload limbs.
Only five size bits are private inputs; the request receives the canonical
computed size, so its actual wire field cannot contain discarded high bits. -/
def trieInlineHeader : Except String NamedCircuit := do
  let rlpPrefix : BVExpr 8 := .extract 56 8 (scalarInput 7)
  let prefixLow : BVExpr 5 := .extract 0 5 rlpPrefix
  let size : BVExpr 5 := .extract 0 5 (scalarInput 3)
  let encodedSize : BVExpr 5 := .bin prefixLow .add (.const 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),zeroExtend size 59,
    zeroExtend (sub size (.const 1)) 59] ++
    (List.range 4).map (fun limb => nodeHashByteSwap (scalarInput (7-limb)))
  let guards := [carry (scalarInput 2),
    zeroExtend (.un .not (anyBit (scalarInput 2))) 63,
    zeroExtend (.bin (.extract 5 3 rlpPrefix) .xor (.const 6)) 61,
    zeroExtend (.un .not (anyBit (.un .not prefixLow))) 63,
    zeroExtend (.bin size .xor encodedSize) 59]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_inline_header"
    circuit := ← lower (Array.replicate 8 64) expression
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[#[constantWord 75,inputWord 0,inputWord 1,outputWord 1] ++ laneInputs 4 4,
      #[constantWord 27,inputWord 2]]
    sends := #[#[constantWord 27,outputWord 0],
      #[constantWord 73,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
        outputWord 1,constantWord 1,constantWord 1,outputWord 2,constantWord 1,
        constantWord 1] ++ laneOutputs 3 4] }

def trieInlineHeaderWorkers : Except String (Array NamedCircuit) := do
  return #[← trieInlineHeader]

end ZkEvm.Circuit
