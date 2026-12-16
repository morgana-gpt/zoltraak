import ZkEvm.Circuit.TriePath

/-! Decode authenticated leaf value bytes into one typed readonly history.
Ready80 consumes direct76 or cached86; no leaf worker recreates76. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Summary payload0–17 is retained in full. Raw account adds source limbs18–37,
timestamps38–42, results43–55 and closing stamp56. Raw storage adds limbs18–25,
stamps26–27, results28–31 and close32. Literal storage adds results18–21/close22.
One source selector follows the closing stamp:0 consumes76,1 consumes cached86. -/
def trieLeafDecode (account literal : Bool) (alignment : Fin 32) : Except String NamedCircuit := do
  let count := if account then 5 else if literal then 0 else 2
  let resultStart := if literal then 18 else if account then 43 else 28
  let resultCount := if account then 13 else 4
  let closeStamp := resultStart+resultCount
  let cached : BVExpr 1 := .extract 0 1 (scalarInput (closeStamp+1))
  let selectorOutput := 4+2*count+(if account then 14 else 5)
  let size : BVExpr 10 := smallVar 3
  let offset : BVExpr 10 := smallVar 12
  let length : BVExpr 7 := .extract 0 7 (scalarInput 13)
  let minimum := if account then 70 else 1
  let maximum := if account then 110 else 33
  let endpoint : BVExpr 11 := .bin (zeroExtend offset 1) .add (zeroExtend length 4)
  let index : BVExpr 10 := .shiftRight offset (.const (5 : BitVec 8))
  let span : BVExpr 8 := .bin (.const (.ofNat 8 alignment.val)) .add (zeroExtend length 1)
  let active := (List.range count).map fun i =>
    if 32*i < alignment.val+minimum then (.const 1 : BVExpr 1)
    else if alignment.val+maximum ≤ 32*i then .const 0
    else unsignedLess (.const (.ofNat 8 (32*i))) span
  let source : BVExpr 1280 := (List.range (if literal then 4 else 4*count)).foldl
    (fun result limb => .bin result .xor (.un (.rotateLeft (64*limb))
      (zeroExtend (scalarInput ((if literal then 14 else 18)+limb)) 1216))) (.const 0)
  let literalShift := BVExpr.append (.extract 0 5 offset) (.const (0 : BitVec 3)) rfl
  let selected := if literal then .shiftRight source literalShift else source
  let window : BVExpr (if account then 896 else 264) :=
    .extract (if literal then 0 else 8*alignment.val) (if account then 896 else 264) selected
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend size 54,
    zeroExtend offset 54,zeroExtend length 57] ++
    (List.range count).map (fun i => zeroExtend (.bin index .add (.const (.ofNat 10 i))) 54) ++
    active.map (fun flag => zeroExtend flag 63) ++
    (List.range (if account then 14 else 5)).map (fun limb => .extract (64*limb) 64 window) ++
    [trieCodecChoose cached (.const 86) (.const 76),
      if account then zeroExtend cached 63 else .const 0,zeroExtend cached 63]
  let mut guards := [carry (scalarInput 4),
    zeroExtend (unsignedLess length (.const (.ofNat 7 minimum))) 63,
    zeroExtend (unsignedLess (.const (.ofNat 7 maximum)) length) 63,
    zeroExtend (.bin endpoint .xor (zeroExtend size 1)) 53,
    smallBorrow (small (if literal then 31 else 532)) size]
  if !account then guards := guards ++ [zeroExtend
    (triePathEqual (.extract 0 8 window) (.const 0x80)) 63]
  if !literal then
    guards := guards ++ [zeroExtend (.bin (.extract 0 5 offset) .xor
      (.const (.ofNat 5 alignment.val))) 59]
    for i in [:count] do guards := guards ++ [triePathGated (active.getD i (.const 0))
      (timestampGuard (scalarInput (18+4*count+i)) (scalarInput 4))]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let summary := fun flag clock => #[flag,inputWord 0,inputWord 1,inputWord 2,
    outputWord 1,clock,constantWord (if literal then 1 else 0),constantWord 3,inputWord 7] ++
    laneInputs 8 4 ++ #[outputWord 2,outputWord 3] ++ laneInputs 14 4
  let decoded := if account then laneInputs resultStart 13 else
    #[constantWord 0] ++ laneInputs resultStart 4 ++ Array.replicate 8 (constantWord 0)
  let history := fun stamp => #[constantWord 79,inputWord 2,stamp,
    constantWord (if account then 1 else 0)] ++ decoded
  let view := fun stamp => #[constantWord 85,inputWord 2,stamp,inputWord 0,
    inputWord 1,outputWord 1,inputWord 4,constantWord (if literal then 1 else 0),
    inputWord 7] ++ laneInputs 8 4 ++ #[outputWord 2,outputWord 3] ++ laneInputs 14 4
  let mut receives := #[summary (outputWord selectorOutput) (inputWord 4) ++
    #[outputWord (selectorOutput+1)],history (inputWord closeStamp),view (constantWord 0)]
  let mut sends := #[summary (constantWord 80) (outputWord 0) ++ #[constantWord (if account then 1 else 0)],
    history (constantWord 0),view (outputWord (selectorOutput+2))]
  for i in [:count] do
    let record := fun stamp => memory 20 (inputWord 2) (outputWord (4+i)) stamp (laneInputs (18+4*i) 4)
    receives := receives.push (record (inputWord (18+4*count+i)))
    sends := sends.push (record (.select (4+count+i) (inputWord 4) (inputWord (18+4*count+i))))
  return {
    name := s!"trie_leaf_decode_{if account then "account" else "storage"}_{if literal then "inline" else s!"buffer_{alignment.val}"}"
    circuit := ← lower (Array.replicate (closeStamp+2) 64) expression
    zeroOutputs := triePathZeroGuards ordinary.length guards.length
    receives
    sends
    calls := #[⟨if account then "trie_account_decode" else "trie_uint256_decode",
      #[outputWord 3] ++ laneOutputs (4+2*count) (if account then 14 else 5),
      laneInputs resultStart resultCount⟩] }

def trieLeafWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for account in [false,true] do
    for alignment in List.finRange 32 do workers := workers.push (← trieLeafDecode account false alignment)
  workers := workers.push (← trieLeafDecode false true 0)
  return workers

end ZkEvm.Circuit
