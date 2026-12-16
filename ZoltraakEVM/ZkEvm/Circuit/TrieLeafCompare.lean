import ZkEvm.Circuit.TrieWork

/-! Compare two distinct authenticated leaf views at a zero-key frontier.
The current virtual path and decoded value are equal by matched ports.
Original cached metadata may differ because path compression has changed. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- A15-word original metadata block omits its separately supplied view ID:
ticket,size,clock,sourceKind,pathLength,path4,valueOffset,valueLength,claim4.
The last role word is the actual decoded value role, not the work role. -/
def trieLeafComparePacket (view block : Nat) (flag clock role : PortWord) : Array PortWord :=
  #[flag,inputWord 0,inputWord block,inputWord view,inputWord (block+1),clock,
    inputWord (block+3),constantWord 3,inputWord (block+4)] ++ laneInputs (block+5) 4 ++
    #[inputWord (block+9),inputWord (block+10)] ++ laneInputs (block+11) 4 ++ #[role]

/-- Inputs0…10 are the zero-key context without count/suffixes;
11/12 old/new view IDs;13…16 common virtual path;
17…31/32…46 original old/new metadata;47…59 common decoded value:
nonce,balanceOrStorage4,storageRoot4,codeHash4. -/
def trieFrontierLeafPair : Except String NamedCircuit := do
  let role : BVExpr 2 := .extract 0 2 (scalarInput 1)
  let ownerTop : BVExpr 32 := .extract 0 32 (scalarInput 4)
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let length : BVExpr 7 := rippleSubtract (.const 64) depth
  let decodeRole : BVExpr 1 := .extract 0 1 role
  let ordinary := [zeroExtend role 62,zeroExtend ownerTop 32,zeroExtend decodeRole 63,
    zeroExtend depth 57,zeroExtend length 57,
    add64 (scalarInput 19) (.const 1),add64 (scalarInput 34) (.const 1)]
  let guards := [zeroExtend (unsignedLess (.const 2) role) 63,
    zeroExtend (.un .not (anyBit (.bin (scalarInput 11) .xor (scalarInput 12)))) 63,
    zeroExtend (unsignedLess (.const 64) depth) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := #[inputWord 0,outputWord 0,inputWord 2,inputWord 3,outputWord 1,inputWord 5,
    outputWord 3] ++ laneInputs 7 4 ++ Array.replicate 9 (constantWord 0)
  let cursor := fun view => #[constantWord 5,inputWord view,outputWord 4,constantWord 0] ++
    laneInputs 13 4
  let value := fun view stamp => #[constantWord 79,inputWord view,stamp,outputWord 2] ++
    laneInputs 47 13
  return {
    name := "trie_frontier_leaf_pair"
    circuit := ← lower (Array.replicate 60 64) expression
    receives := #[trieWorkMessage context (cursor 11) (cursor 12),
      trieLeafComparePacket 11 17 (constantWord 80) (outputWord 5) (outputWord 2),
      trieLeafComparePacket 12 32 (constantWord 80) (outputWord 6) (outputWord 2),
      value 11 (constantWord 0),value 12 (constantWord 0)]
    sends := #[trieLeafComparePacket 11 17 (constantWord 86) (inputWord 19) (outputWord 2),
      trieLeafComparePacket 12 32 (constantWord 86) (inputWord 34) (outputWord 2),
      value 11 (constantWord 1),value 12 (constantWord 1)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieLeafCompareWorkers : Except String (Array NamedCircuit) := do
  return #[← trieFrontierLeafPair]

end ZkEvm.Circuit
