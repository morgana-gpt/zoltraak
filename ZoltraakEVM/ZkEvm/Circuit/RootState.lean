import ZkEvm.Circuit.TrieWork

/-! Public paired account roots authorize one role-1 root traversal.
The selected-address set is private; its work must close through actual
account/storage histories. No execution status selects an unchanged root. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Public physical inputs0…9: run,generation,oldRoot4,newRoot4. -/
def rootStateClaim : Array PortWord :=
  #[constantWord 100] ++ laneInputs 0 10

/-- A canonical account root permits hashed opening at depth0. -/
def rootStateCursor (firstDigestInput : Nat) : Array PortWord :=
  #[constantWord 1,constantWord 0,constantWord 0,constantWord 2] ++
    laneInputs firstDigestInput 4

/-- An empty selection has literal-zero count/suffixes. A nonempty selection
adds count32 at10 and full secure-address suffixes at11…14/15…18.
Account scope is canonical0, distinct from the selected accounts' owners. -/
def rootStateGate (selected : Bool) : Except String NamedCircuit := do
  let count : BVExpr 32 := .extract 0 32 (scalarInput 10)
  let ⟨_,expression⟩ := packWords
    [zeroExtend count 32,zeroExtend (.un .not (anyBit count)) 63]
  let context := #[inputWord 0,constantWord 1] ++
    Array.replicate 3 (constantWord 0) ++ #[inputWord 1,constantWord 0] ++
    Array.replicate 4 (constantWord 0) ++
    (if selected then #[outputWord 0] ++ laneInputs 11 8 else
      Array.replicate 9 (constantWord 0))
  return {
    name := if selected then "root_state_selected" else "root_state_empty"
    circuit := ← if selected then lower (Array.replicate 19 64) expression else
      lower (Array.replicate 10 64) (.const (0 : BitVec 0))
    receives := #[rootStateClaim]
    sends := #[trieWorkMessage context (rootStateCursor 2) (rootStateCursor 6)]
    zeroOutputs := if selected then (Array.range 64).map (· + 64) else #[] }

def rootStateComponents : Except String (Array NamedCircuit) := do
  return #[← rootStateGate false,← rootStateGate true]

end ZkEvm.Circuit
