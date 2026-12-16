import ZkEvm.Circuit.TrieLeaf
import ZkEvm.Circuit.TrieWork

/-! Terminal committed-storage binding. Actual cached leaf decoding and a
native secure-slot hash bind the old/new trie values to the existing current
and immutable-original KV histories. This is one terminal stage, without
root admission, a storage service or invented parser summaries. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive TrieStorageValueCase where
  | emptyEmpty | emptyLeaf | leafEmpty | distinctLeaves | sharedLeaf
  deriving DecidableEq

def TrieStorageValueCase.name : TrieStorageValueCase → String
  | .emptyEmpty => "empty_empty"
  | .emptyLeaf => "empty_leaf"
  | .leafEmpty => "leaf_empty"
  | .distinctLeaves => "distinct_leaf_leaf"
  | .sharedLeaf => "shared_leaf_leaf"

def TrieStorageValueCase.oldPresent : TrieStorageValueCase → Bool
  | .emptyEmpty | .emptyLeaf => false
  | _ => true

def TrieStorageValueCase.newPresent : TrieStorageValueCase → Bool
  | .emptyEmpty | .leafEmpty => false
  | _ => true

def TrieStorageValueCase.leafBlocks : TrieStorageValueCase → List Nat
  | .emptyEmpty => []
  | .distinctLeaves => [15,35]
  | _ => [15]

/-- Each block is UID,ticket,size,originalClock,sourceKind,originalPathLength,
originalPath4,valueOffset,valueLength,claim4,decodedStorage4. Run is common.
Cached86 and Ready80 share all original metadata, differing only in clock. -/
def trieStorageLeafPacket (block : Nat) (flag clock : PortWord) : Array PortWord :=
  #[flag,inputWord 0,inputWord (block+1),inputWord block,inputWord (block+2),clock,
    inputWord (block+4),constantWord 3,inputWord (block+5)] ++ laneInputs (block+6) 4 ++
    #[inputWord (block+10),inputWord (block+11)] ++ laneInputs (block+12) 4 ++ #[constantWord 0]

def trieStorageLeafHistory (block : Nat) (stamp : PortWord) : Array PortWord :=
  #[constantWord 79,inputWord block,stamp,constantWord 0,constantWord 0] ++
    laneInputs (block+16) 4 ++ Array.replicate 8 (constantWord 0)

def trieStorageTerminalCursor (present : Bool) (block : Nat) : Array PortWord :=
  if present then #[constantWord 5,inputWord block,constantWord 0,constantWord 0] ++
    Array.replicate 4 (constantWord 0)
  else Array.replicate 8 (constantWord 0)

/-- Common inputs 0…14: run,owner3,generation,rawSlot4,prefix4,currentFinalTS,
originalFinalTS. Present leaf blocks contain twenty words as specified above.
The shared case uses one block for both cursors; the distinct case uses two. -/
def trieStorageValue (valueCase : TrieStorageValueCase) : Except String NamedCircuit := do
  let ownerTop : BVExpr 32 := .extract 0 32 (scalarInput 3)
  let blocks := valueCase.leafBlocks
  let ordinary := zeroExtend ownerTop 32 :: blocks.map (fun block =>
    add64 (scalarInput (block+3)) (.const 1))
  let guards := if valueCase == .distinctLeaves then
      [zeroExtend (.un .not (anyBit (.bin (scalarInput 15) .xor (scalarInput 35)))) 63]
    else []
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let owner := #[inputWord 1,inputWord 2,outputWord 0]
  let key := laneInputs 5 4
  let context := #[inputWord 0,constantWord 0] ++ owner ++ #[inputWord 4,constantWord 64] ++
    laneInputs 9 4 ++ #[constantWord 1] ++ Array.replicate 8 (constantWord 0)
  let newBlock := if valueCase == .distinctLeaves then 35 else 15
  let oldCursor := trieStorageTerminalCursor valueCase.oldPresent 15
  let newCursor := trieStorageTerminalCursor valueCase.newPresent newBlock
  let zeroValue := Array.replicate 4 (constantWord 0)
  let oldValue := if valueCase.oldPresent then laneInputs 31 4 else zeroValue
  let newValue := if valueCase.newPresent then laneInputs (newBlock+16) 4 else zeroValue
  let record := fun space stamp value => kvPort (constantWord space) owner (inputWord 4) key stamp value
  let mut sends := #[record 11 (constantWord 0) oldValue,record 15 (constantWord 0) oldValue]
  let mut receives := #[trieWorkMessage context oldCursor newCursor,
    record 11 (inputWord 13) newValue,record 15 (inputWord 14) oldValue]
  for (block,index) in blocks.zipIdx do
    sends := sends ++ #[
      trieStorageLeafPacket block (constantWord 86) (inputWord (block+3)),
      trieStorageLeafHistory block (constantWord 1)]
    receives := receives ++ #[
      trieStorageLeafPacket block (constantWord 80) (outputWord (index+1)),
      trieStorageLeafHistory block (constantWord 0)]
  return {
    name := s!"trie_storage_value_{valueCase.name}"
    circuit := ← lower (Array.replicate (15+20*blocks.length) 64) expression
    receives
    sends
    calls := #[⟨"trie_hash_slot",key,laneInputs 9 4⟩]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieStorageValueWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for valueCase in [TrieStorageValueCase.emptyEmpty,.emptyLeaf,.leafEmpty,.distinctLeaves,.sharedLeaf] do
    workers := workers.push (← trieStorageValue valueCase)
  return workers

end ZkEvm.Circuit
