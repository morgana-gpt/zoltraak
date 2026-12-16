import ZkEvm.Circuit.CodeLoading
import ZkEvm.Circuit.CreationAddress

/-! Creation metadata orchestration after account prechecks. CREATE requests
a scan-only initcode snapshot; CREATE2 requests its actual hash as well. Both
join the existing address service. No account, gas or nonce state is changed. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- The28 admitted fields retain their positions in every private packet.
Only the resource clock changes at the loader join; suffixes append metadata. -/
def creationCodeRecord (flag : Nat) (clock opcode : PortWord)
    (suffix : Array PortWord := #[]) : Array PortWord :=
  #[constantWord flag] ++ (Array.range 28).map (fun field =>
    if field = 2 then clock else if field = 3 then opcode else inputWord field) ++ suffix

def creationCodeLoadStart : Except String NamedCircuit := do
  let create2 : BVExpr 1 := .extract 0 1 (scalarInput 3)
  let kind : BVExpr 64 := .bin (.const 3) .xor
    (.shiftLeft (zeroExtend create2 63) (.const (1 : BitVec 8)))
  let opcode : BVExpr 64 := .bin (.const 0xf0) .xor
    (.bin (zeroExtend create2 63) .or
      (.shiftLeft (zeroExtend create2 63) (.const (2 : BitVec 8))))
  let ⟨_,expression⟩ := packWords [kind,opcode]
  return {
    name := "creation_code_load_start"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[creationCodeRecord 45 (inputWord 2) (outputWord 1)]
    sends := #[creationCodeRecord 46 (inputWord 2) (outputWord 1),
      #[constantWord 36,inputWord 0,inputWord 1,inputWord 2,inputWord 25,
        outputWord 0,inputWord 4,inputWord 24]] }

/-- Inputs0–27 are the admitted packet payload,28 loader end clock,29
initcode handle. CREATE2 additionally supplies digest limbs at30–33. -/
def creationCodeLoadJoin (create2 : Bool) : Except String NamedCircuit := do
  let opcode := constantWord (if create2 then 0xf5 else 0xf0)
  let ⟨_,expression⟩ := packWords [zeroExtend (.extract 0 32 (scalarInput 14)) 32,
    borrow (scalarInput 28) (scalarInput 2)]
  let digest := if create2 then laneInputs 30 4 else Array.replicate 4 (constantWord 0)
  let parameter := if create2 then laneInputs 20 4 else
    #[inputWord 26,constantWord 0,constantWord 0,constantWord 0]
  return {
    name := if create2 then "helper_CREATE2_0xF5_code_load_join" else "helper_CREATE_0xF0_code_load_join"
    circuit := ← lower (Array.replicate (if create2 then 34 else 30) 64) expression
    zeroOutputs := (Array.range 64).map (· + 64)
    receives := #[creationCodeRecord 46 (inputWord 2) opcode,
      #[constantWord (if create2 then 40 else 44),inputWord 0,inputWord 1,
        inputWord 28,inputWord 29,inputWord 25] ++ (if create2 then digest else #[])]
    sends := #[creationCodeRecord 47 (inputWord 28) opcode #[inputWord 29],
      #[constantWord 41,inputWord 0,inputWord 1,constantWord (if create2 then 1 else 0),
        inputWord 12,inputWord 13,outputWord 0] ++ parameter ++ digest] }

/-- Inputs0–28 are the address-pending payload,29–31 the returned target.
Address derivation does not advance resource clocks. -/
def creationCodeAddressJoin : Except String NamedCircuit := do
  let target := #[inputWord 29,inputWord 30,outputWord 0]
  return {
    name := "creation_code_address_join"
    circuit := ← lower (Array.replicate 32 64)
      (zeroExtend (.extract 0 32 (scalarInput 31)) 32)
    receives := #[creationCodeRecord 47 (inputWord 2) (inputWord 3) #[inputWord 28],
      #[constantWord 42,inputWord 0,inputWord 1] ++ target]
    sends := #[creationCodeRecord 49 (inputWord 2) (inputWord 3) (#[inputWord 28] ++ target)] }

def creationCodeWorkers : Except String (Array NamedCircuit) := do
  return #[← creationCodeLoadStart,← creationCodeLoadJoin false,
    ← creationCodeLoadJoin true,← creationCodeAddressJoin]

end ZkEvm.Circuit
