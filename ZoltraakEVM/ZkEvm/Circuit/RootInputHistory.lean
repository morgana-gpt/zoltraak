import ZkEvm.Circuit.RootTransientWarmth

/-! Authoritative literal input/environment rows bind readonly histories.
Public normalization supplies these facts from one admitted message.
This is neither a witness-driven lookup oracle nor a commitment opening. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Inputs8=[run,globally unique inputOwner,index59,word4,finalTS]. The
public provider derives this word/index from the exact admitted full64
view, including deterministic zero padding outside its boundary bytes. -/
def rootInputDeclare : Except String NamedCircuit := do
  let index := zeroExtend (.extract 0 59 (scalarInput 2)) 5
  let record := fun stamp => memory 2 (inputWord 1) (outputWord 0) stamp (laneInputs 3 4)
  return {
    name := "root_input_declare"
    circuit := ← lower (Array.replicate 8 64) index
    receives := #[#[constantWord 101,constantWord 2,inputWord 0,inputWord 1,outputWord 0] ++ laneInputs 3 4,
      record (inputWord 7)]
    sends := #[record (constantWord 0)] }

/-- Inputs10=[run,key256,value256,finalTS]. Namespace18 rows cover the
complete valid BLOCKHASH window, including map getD0 entries;19 covers
all blob-array elements. The same literal context supplies environment90. -/
def rootHistoryDeclare (blockHash : Bool) : Except String NamedCircuit := do
  let space := if blockHash then 18 else 19
  let record := fun stamp => kvPort (constantWord space)
    (Array.replicate 3 (constantWord 0)) (inputWord 0) (laneInputs 1 4) stamp (laneInputs 5 4)
  return {
    name := if blockHash then "root_block_history_declare" else "root_blob_history_declare"
    circuit := ← lower (Array.replicate 10 64) (scalarInput 0)
    receives := #[#[constantWord 101,constantWord 3,constantWord space,inputWord 0] ++ laneInputs 1 8,
      record (inputWord 9)]
    sends := #[record (constantWord 0)] }

def rootInputHistoryWorkers : Except String (Array NamedCircuit) := do
  return #[← rootInputDeclare,← rootHistoryDeclare true,← rootHistoryDeclare false]

end ZkEvm.Circuit
