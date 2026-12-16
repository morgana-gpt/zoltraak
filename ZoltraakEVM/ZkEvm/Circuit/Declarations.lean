import ZkEvm.Circuit.CopySlices

/-! Scratch memory declarations share one checked namespace parameter.
The owner supplies the declaration demand and the initial/final history
endpoints. Batches of sixteen, eight and one keys share the same cursor protocol. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def declareControl (space cursor : PortWord) : Array PortWord :=
  #[constantWord 4, space, inputWord 0, inputWord 1, cursor, inputWord 3, inputWord 4]

/-- This family owns channel 107. Immutable node declarations retain channel 4,
so their unrestricted namespace cannot enter a zero-initialized scratch batch. -/
def scratchDeclarationControl (space cursor : PortWord) : Array PortWord :=
  #[constantWord 107,space,inputWord 0,inputWord 1,cursor,inputWord 3,inputWord 4]

def scratchNamespace : BVExpr 64 := zeroExtend (.extract 0 5 (scalarInput 5)) 59

/-- Only the zero-initialized RAM, stack, cold-frame and log-metadata stores
share this declaration family. Immutable node histories retain their own body. -/
def scratchNamespaceAllowed : BVExpr 1 :=
  let space : BVExpr 5 := .extract 0 5 (scalarInput 5)
  [0,3,4,21].foldl (fun allowed namespaceId =>
    .bin allowed .or (.un .not (anyBit (.bin space .xor (.const namespaceId))))) (.const 0)

def scratchNamespaceBounds : Array Nat := copyScalarBounds 5 5

/-- Variables 0–5 are run, owner, preceding key plus one, word limit,
final clock and namespace. Each row has key, last timestamp and final value. -/
def declareScratchWords (count : Fin 17) : Except String NamedCircuit := do
  let mut widths := #[64,64,64,64,64,64]
  for _ in [:count.val] do
    widths := widths ++ #[64,64,256]
  let key := fun row => scalarInput (6 + 3 * row)
  let stamp := fun row => scalarInput (7 + 3 * row)
  let last := if count.val = 0 then scalarInput 2 else add64 (key (count.val - 1)) (scalarConstant 1)
  let mut guards := []
  for i in [:count.val] do
    let outOfOrder := if i = 0 then borrow (key i) (scalarInput 2) else
      zeroExtend (.un .not (scalarLess (key (i - 1)) (key i))) 63
    guards := guards ++ [
      outOfOrder,
      zeroExtend (.un .not (scalarLess (key i) (scalarInput 3))) 63,
      borrow (scalarInput 4) (stamp i)]
  let ⟨_, expr⟩ := packWords (last :: scratchNamespace :: guards)
  let circuit ← lower widths expr
  let space := outputWord 1
  let mut sends := #[scratchDeclarationControl space (outputWord 0)]
  let mut receives := #[scratchDeclarationControl space (inputWord 2)]
  for i in [:count.val] do
    let word := 6 + 6 * i
    let value := #[inputWord (word + 2),inputWord (word + 3),inputWord (word + 4),inputWord (word + 5)]
    sends := sends.push (copyMemory space (inputWord 1) (inputWord word) (constantWord 0)
      #[constantWord 0,constantWord 0,constantWord 0,constantWord 0])
    receives := receives.push (copyMemory space (inputWord 1) (inputWord word) (inputWord (word + 1)) value)
  return {
    name := s!"declare_scratch_{count.val}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 128)
    sends
    receives }

def declareScratchAnchor : Except String NamedCircuit := do
  let ⟨_, expression⟩ := packWords [scratchNamespace,zeroExtend (.un .not scratchNamespaceAllowed) 63]
  return {
    name := "declare_scratch_anchor"
    circuit := ← lower (Array.replicate 6 64) expression
    zeroInputs := scratchNamespaceBounds
    zeroOutputs := (Array.range 64).map (· + 64)
    sends := #[scratchDeclarationControl (outputWord 0) (constantWord 0)]
    receives := #[
      #[constantWord 5,outputWord 0,inputWord 0,inputWord 1,inputWord 3,inputWord 4],
      scratchDeclarationControl (outputWord 0) (inputWord 2)] }

def scratchDeclarationWorkers : Except String (Array NamedCircuit) := do
  return #[← declareScratchAnchor,← declareScratchWords ⟨1,by decide⟩,
    ← declareScratchWords ⟨8,by decide⟩,← declareScratchWords ⟨16,by decide⟩]

/-- Constant-namespace anchor retained for the specialized immutable-node
declaration protocol. Its input layout and public name remain unchanged. -/
def declareAnchor (space : Nat) : Except String NamedCircuit := do
  let circuit ← lower #[64,64,64,64,64] (scalarInput 2)
  return {
    name := s!"declare_anchor_{space}"
    circuit
    sends := #[declareControl (constantWord space) (constantWord 0)]
    receives := #[
      #[constantWord 5,constantWord space,inputWord 0,inputWord 1,inputWord 3,inputWord 4],
      declareControl (constantWord space) (inputWord 2)] }

def concreteComponents : Except String (Array NamedCircuit) := do
  return (← copySliceComponents) ++ (← scratchDeclarationWorkers)

end ZkEvm.Circuit
