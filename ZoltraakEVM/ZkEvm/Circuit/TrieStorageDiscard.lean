import ZkEvm.Circuit.TrieStorageValue

/-! Conditional storage discard for a final absent account. Only an
account-removal terminal may authorize role2 work; root admission must not
produce it. These consumers authenticate the initial map and real execution
histories without proposing a final persisted storage map or authorizing
account removal themselves. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Common inputs 0…18 are the committed-storage common fifteen followed by four
arbitrary final-current limbs. The present initial leaf block starts at 19 and
uses the same twenty-word metadata/value layout as TrieStorageValue. Both work
cursors refer to the same initial map, including the same UID if present. -/
def trieStorageDiscard (present : Bool) : Except String NamedCircuit := do
  let ownerTop : BVExpr 32 := .extract 0 32 (scalarInput 3)
  let ordinary := zeroExtend ownerTop 32 ::
    (if present then [add64 (scalarInput 22) (.const 1)] else [])
  let ⟨_,expression⟩ := packWords ordinary
  let owner := #[inputWord 1,inputWord 2,outputWord 0]
  let key := laneInputs 5 4
  let context := #[inputWord 0,constantWord 2] ++ owner ++ #[inputWord 4,constantWord 64] ++
    laneInputs 9 4 ++ #[constantWord 1] ++ Array.replicate 8 (constantWord 0)
  let initialCursor := trieStorageTerminalCursor present 19
  let oldValue := if present then laneInputs 35 4 else Array.replicate 4 (constantWord 0)
  let finalCurrentValue := laneInputs 15 4
  let record := fun space stamp value => kvPort (constantWord space) owner (inputWord 4) key stamp value
  let mut sends := #[record 11 (constantWord 0) oldValue,record 15 (constantWord 0) oldValue]
  let mut receives := #[trieWorkMessage context initialCursor initialCursor,
    record 11 (inputWord 13) finalCurrentValue,record 15 (inputWord 14) oldValue]
  if present then
    sends := sends ++ #[
      trieStorageLeafPacket 19 (constantWord 86) (inputWord 22),
      trieStorageLeafHistory 19 (constantWord 1)]
    receives := receives ++ #[
      trieStorageLeafPacket 19 (constantWord 80) (outputWord 1),
      trieStorageLeafHistory 19 (constantWord 0)]
  return {
    name := if present then "trie_storage_discard_leaf" else "trie_storage_discard_empty"
    circuit := ← lower (Array.replicate (if present then 39 else 19) 64) expression
    receives
    sends
    calls := #[⟨"trie_hash_slot",key,laneInputs 9 4⟩] }

def trieStorageDiscardWorkers : Except String (Array NamedCircuit) := do
  return #[← trieStorageDiscard false,← trieStorageDiscard true]

end ZkEvm.Circuit
