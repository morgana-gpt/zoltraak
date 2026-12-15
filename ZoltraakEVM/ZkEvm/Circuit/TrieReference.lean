import ZkEvm.Circuit.TrieCodec

/-! Bounded child-reference decoding for Ethereum trie nodes. Inline bytes
are returned left-aligned in one EVM word. Their node contents are validated
by the traversal's node parser, separately from this outer-form decoder. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Inputs are available parent bytes and five little-endian byte carriers.
Results are consumed bytes, reference kind (0 empty,1 hash,2 inline), inline
byte length, and four low-first EVM payload limbs. -/
def trieChildReferenceDecode : Except String NamedCircuit := do
  let available : BVExpr 10 := .extract 0 10 (scalarInput 0)
  let rlpPrefix := trieCodecEncodedByte 0
  let empty := BVExpr.un .not (anyBit (.bin rlpPrefix .xor (.const 0x80)))
  let hashed := BVExpr.un .not (anyBit (.bin rlpPrefix .xor (.const 0xa0)))
  let inlineReference := BVExpr.bin (.un .not (unsignedLess rlpPrefix (.const 0xc0)))
    .and (.un .not (unsignedLess (.const 0xde) rlpPrefix))
  let inlineSize : BVExpr 6 := .extract 0 6
    (.bin (rippleSubtract rlpPrefix (.const 0xc0)) .add (.const 1))
  let consumed : BVExpr 10 := trieCodecChoose hashed (.const 33)
    (trieCodecChoose inlineReference (zeroExtend inlineSize 4) (.const 1))
  let kind : BVExpr 64 := trieCodecChoose hashed (.const 1)
    (trieCodecChoose inlineReference (.const 2) (.const 0))
  let payloadLimb := fun limb =>
    let firstByte := 8*(3-limb)
    let bytes := (List.range 8).map fun byte =>
      let position := firstByte+byte
      let fromHash := trieCodecEncodedByte (position+1)
      let fromInline := trieCodecEncodedByte position
      let live := BVExpr.bin inlineReference .and
        (unsignedLess (.const (.ofNat 6 position)) inlineSize)
      trieCodecChoose hashed fromHash
        (.bin fromInline .and (.replicate 8 live rfl))
    (bytes.zipIdx).foldl (fun result entry => .bin result .xor
      (.un (.rotateLeft (8*(7-entry.2))) (zeroExtend entry.1 56)))
      (.const 0 : BVExpr 64)
  let ordinary := [zeroExtend consumed 54,kind,
    zeroExtend (.bin inlineSize .and (.replicate 6 inlineReference rfl)) 58] ++
    (List.range 4).map payloadLimb
  let valid := BVExpr.bin (.bin empty .or hashed) .or inlineReference
  let guards := [zeroExtend (.un .not valid) 63,
    zeroExtend (unsignedLess (.const 532) available) 63,
    zeroExtend (unsignedLess available consumed) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_child_reference_decode"
    circuit := ← lower (Array.replicate 6 64) expression
    returns := some 7
    zeroInputs := copyScalarBounds 0 10
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def trieReferenceWorkers : Except String (Array NamedCircuit) := do
  return #[← trieChildReferenceDecode]

end ZkEvm.Circuit
