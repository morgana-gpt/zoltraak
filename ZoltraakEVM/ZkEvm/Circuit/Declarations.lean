import ZkEvm.Circuit.CopySlices

/-! Scratch memory declarations are batched. Each component handles a
static number of sorted keys in one frame and one namespace. The owner
of a frame supplies the initial and final declaration-control tokens. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def declareControl (space : Nat) (cursor : PortWord) : Array PortWord :=
  #[constantWord 4, constantWord space, inputWord 0, inputWord 1, cursor, inputWord 3, inputWord 4]

/-- Variables 0–4 are execution ID, frame ID, preceding key plus one,
word limit and final clock. Each row has key, last timestamp and value. -/
def declareWords (space : Nat) (count : Fin 9) (immutable : Bool := false) : Except String NamedCircuit := do
  let mut widths := #[64,64,64,64,64]
  for _ in [:count.val] do
    widths := widths ++ #[64,64,256]
  let key := fun row => scalarInput (5 + 3 * row)
  let stamp := fun row => scalarInput (6 + 3 * row)
  let last := if count.val = 0 then scalarInput 2 else add64 (key (count.val - 1)) (scalarConstant 1)
  let mut guards := []
  for i in [:count.val] do
    let before := if i = 0 then scalarInput 2 else add64 (key (i - 1)) (scalarConstant 1)
    guards := guards ++ [
      borrow (key i) before,
      borrow (sub (scalarInput 3) (scalarConstant 1)) (key i),
      borrow (scalarInput 3) (scalarConstant 1),
      borrow (scalarInput 4) (stamp i),
      carry (key i)]
  let ⟨_, expr⟩ := packWords (last :: guards)
  let circuit ← lower widths expr
  let mut sends := #[declareControl space (outputWord 0)]
  let mut receives := #[declareControl space (inputWord 2)]
  for i in [:count.val] do
    let word := 5 + 6 * i
    let value := #[inputWord (word + 2),inputWord (word + 3),inputWord (word + 4),inputWord (word + 5)]
    let initial := if immutable then value else #[constantWord 0,constantWord 0,constantWord 0,constantWord 0]
    sends := sends.push (copyMemory (constantWord space) (inputWord 1) (inputWord word) (constantWord 0) initial)
    receives := receives.push (copyMemory (constantWord space) (inputWord 1) (inputWord word) (inputWord (word + 1)) value)
  return {
    name := s!"declare_{if immutable then "immutable" else "scratch"}_{space}_{count.val}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64)
    sends
    receives }

abbrev declareScratch (space : Nat) (count : Fin 9) := declareWords space count false

def declareAnchor (space : Nat) : Except String NamedCircuit := do
  let circuit ← lower #[64,64,64,64,64] (scalarInput 2)
  return {
    name := s!"declare_anchor_{space}"
    circuit
    sends := #[declareControl space (constantWord 0)]
    receives := #[
      #[constantWord 5,constantWord space,inputWord 0,inputWord 1,inputWord 3,inputWord 4],
      declareControl space (inputWord 2)] }

def concreteComponents : Except String (Array NamedCircuit) := do
  let mut result ← copySliceComponents
  for space in [0,3] do
    result := result.push (← declareAnchor space)
    for count in List.finRange 9 do
      if count.val > 0 then result := result.push (← declareScratch space count)
  return result

end ZkEvm.Circuit
