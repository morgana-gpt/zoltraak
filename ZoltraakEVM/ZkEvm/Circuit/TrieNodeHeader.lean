import ZkEvm.Circuit.NodeHash

/-! Consume an authenticated node-hash completion and decode its outer RLP
header. This certifies the exact buffer extent and outer empty/list form;
the subtree worker still checks fields, compact paths and node shape. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive TrieNodeHeaderKind where
  | empty | shortList | longList1 | longList2
  deriving DecidableEq

/-- Inputs: run,ticket,node owner,unused former size slot,completion clock,
four little-endian source limbs, previous timestamp of source word0, and
four EVM low-first digest limbs. The complete digest claim stays in result73.
The computed RLP size is bound directly to the hash-completion receive. -/
def trieNodeHeader (kind : TrieNodeHeaderKind) : Except String NamedCircuit := do
  let rlpPrefix : BVExpr 10 := zeroExtend (.extract 0 8 (scalarInput 5)) 2
  let byte1 : BVExpr 10 := zeroExtend (.extract 8 8 (scalarInput 5)) 2
  let byte2 : BVExpr 10 := zeroExtend (.extract 16 8 (scalarInput 5)) 2
  let (payload,headerBytes,formGuards,name) := match kind with
    | .empty => (small 0,1,[zeroExtend (.bin rlpPrefix .xor (small 0x80)) 54],"empty")
    | .shortList => (rippleSubtract rlpPrefix (small 0xc0),1,
        [smallBorrow rlpPrefix (small 0xc0),smallBorrow (small 0xf7) rlpPrefix],"short_list")
    | .longList1 => (byte1,2,
        [zeroExtend (.bin rlpPrefix .xor (small 0xf8)) 54,smallBorrow byte1 (small 56)],"long_list_1")
    | .longList2 => (.bin (.shiftLeft byte1 (.const (8 : BitVec 8))) .or byte2,3,
        [zeroExtend (.bin rlpPrefix .xor (small 0xf9)) 54,
          smallBorrow byte1 (small 1),smallBorrow (small 2) byte1],"long_list_2")
  let encodedSize := BVExpr.bin payload .add (small headerBytes)
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend payload 54,
    zeroExtend encodedSize 54]
  let guards := formGuards ++ [smallBorrow (small 532) encodedSize,
    carry (scalarInput 4),timestampGuard (scalarInput 9) (scalarInput 4)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let record := fun clock => memory 20 (inputWord 2) (constantWord 0) clock (laneInputs 5 4)
  return {
    name := s!"trie_node_header_{name}"
    circuit := ← lower (Array.replicate 14 64) expression
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[#[constantWord 11,inputWord 0,inputWord 1,inputWord 2,outputWord 2,inputWord 4] ++
      laneInputs 10 4,
      record (inputWord 9)]
    sends := #[#[constantWord 73,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
      outputWord 2,outputWord 0,constantWord headerBytes,outputWord 1,
      constantWord (if kind == .empty then 0 else 1),constantWord 0] ++ laneInputs 10 4,
      record (inputWord 4)] }

def trieNodeHeaderWorkers : Except String (Array NamedCircuit) := do
  return #[← trieNodeHeader .empty,← trieNodeHeader .shortList,
    ← trieNodeHeader .longList1,← trieNodeHeader .longList2]

end ZkEvm.Circuit
