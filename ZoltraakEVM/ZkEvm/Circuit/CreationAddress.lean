import ZkEvm.Circuit.KeccakSlices

/-! CREATE and CREATE2 address derivation. Each request constructs one short
Keccak preimage and calls the distinguished finalizer. The nonce alignment is
bounded to one 64-bit word; no permutation circuit or temporary RAM is used. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def creationAddressChoose {width : Nat} (condition : BVExpr 1)
    (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

/-- Fixed big-endian byte of a value stored in low-limb-first scalars. -/
def creationAddressByte (first size position : Nat) : BVExpr 8 :=
  let bit := 8 * (size - 1 - position)
  .extract (bit % 64) 8 (scalarInput (first + bit / 64))

def creationAddressLane (byteAt : Nat → BVExpr 8) (lane : Nat) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * byte)) (zeroExtend (byteAt (8 * lane + byte)) 56))) (.const 0)

/-- Local inputs0–1: run/ticket;2–4: creator160;5: nonce64 for
CREATE, or5–8: salt256 and9–12: initcode digest256 for CREATE2.
Private native digest lanes start at6 for CREATE and13 for CREATE2. -/
def creationAddressWorker (create2 : Bool) : Except String NamedCircuit := do
  let nativeFirst := if create2 then 13 else 6
  let nonce := scalarInput 5
  let largeNonce := anyBit (.extract 7 57 nonce)
  let leadingBytes : BVExpr 3 := .extract 3 3 (.un .clz nonce)
  let nonceBytes : BVExpr 4 := rippleSubtract (.const 8) (zeroExtend leadingBytes 1)
  let tailBytes : BVExpr 4 := .bin nonceBytes .and (.replicate 4 largeNonce rfl)
  let nonceTag := creationAddressChoose largeNonce
    (.bin (.const 128) .add (zeroExtend nonceBytes 4))
    (creationAddressChoose (anyBit nonce) (.extract 0 8 nonce) (.const 128))
  let alignedNonce : BVExpr 64 := .shiftLeft nonce
    (.append leadingBytes (.const (0 : BitVec 3)) rfl : BVExpr 6)
  let byteAt := fun position => if create2 then
      if position = 0 then (.const 255 : BVExpr 8)
      else if position < 21 then creationAddressByte 2 20 (position-1)
      else if position < 53 then creationAddressByte 5 32 (position-21)
      else if position < 85 then creationAddressByte 9 32 (position-53)
      else .const 0
    else if position = 0 then .bin (.const 214) .add (zeroExtend tailBytes 4)
      else if position = 1 then .const 148
      else if position < 22 then creationAddressByte 2 20 (position-2)
      else if position = 22 then nonceTag
      else if position < 31 then .extract (8 * (30-position)) 8 alignedNonce
      else .const 0
  let length : BVExpr 64 := if create2 then .const 85 else
    zeroExtend (.bin (.const 23) .add (zeroExtend tailBytes 4) : BVExpr 8) 56
  let target := [keccakSliceByteSwap (scalarInput (nativeFirst+3)),
    keccakSliceByteSwap (scalarInput (nativeFirst+2)),
    zeroExtend (.extract 0 32 (keccakSliceByteSwap (scalarInput (nativeFirst+1)))) 32]
  let ordinary := (List.range 17).map (creationAddressLane byteAt) ++ [length] ++ target ++
    [zeroExtend (.extract 0 32 (scalarInput 4)) 32]
  let ⟨_,expression⟩ := packWords ordinary
  let creator := #[inputWord 2,inputWord 3,outputWord 21]
  let parameter := if create2 then laneInputs 5 4 else
    #[inputWord 5,constantWord 0,constantWord 0,constantWord 0]
  let initDigest := if create2 then laneInputs 9 4 else Array.replicate 4 (constantWord 0)
  return {
    name := if create2 then "helper_CREATE2_0xF5_address" else "helper_CREATE_0xF0_address"
    circuit := ← lower (Array.replicate (nativeFirst+4) 64) expression
    receives := #[#[constantWord 41,inputWord 0,inputWord 1,
      constantWord (if create2 then 1 else 0)] ++ creator ++ parameter ++ initDigest]
    sends := #[#[constantWord 42,inputWord 0,inputWord 1] ++ laneOutputs 18 3]
    calls := #[⟨"keccak_final",Array.replicate 25 (constantWord 0) ++
      laneOutputs 0 17 ++ #[outputWord 17],laneInputs nativeFirst 4⟩] }

def creationAddressWorkers : Except String (Array NamedCircuit) := do
  return #[← creationAddressWorker false,← creationAddressWorker true]

end ZkEvm.Circuit
