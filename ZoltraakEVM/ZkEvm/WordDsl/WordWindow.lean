import ZkEvm.WordDsl.StackStep

/-! A reusable 32-byte window in two consecutive EVM words.

The first word precedes the second in big-endian byte order. For byte offset
b in 0..31, the result is the next 32 bytes beginning at b in first||second.
Each public q in 0..3 handles b = 8*q + r, r in 0..7. Resource reads and pure
calls belong to the caller; this fragment supplies only word instructions,
its explicit offset assertion and a typed result.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.WordWindow
open StackStep

structure Fragment where
  instructions : Array Instruction
  assertions : Array Assertion
  result : Word256

/-- The checked low-three-bit byte coordinate produced by either fragment. -/
def byteInLimb (registerPrefix : String) : Expr := word s!"{registerPrefix}_byte_in_limb"

def fragment (registerPrefix : String) (first second : Word256)
    (byteOffset : Expr) (wholeWords : Fin 4) : Fragment := Id.run do
  let q := wholeWords.val
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  -- Little-endian limbs of the big-endian concatenation first||second.
  let joined := second.toArray ++ first.toArray
  let wordAt := fun position => (joined[position]?).getD (literal 0)
  let values := (Array.range 4).map fun i => wordAt (4 - q + i)
  let results := (Array.range 4).map (fun i => localName s!"result_{i}" s!"Window output limb {i}") ++
    #[localName "mask" "One mask shared by the four window limbs"] ++
    (Array.range 4).map (fun i => localName s!"retained_{i}" s!"Retained window input limb {i}") ++
    #[localName "fill_part" "Retained bits from the neighboring boundary limb"]
  return {
    instructions := #[
      ⟨#[localName "byte_in_limb" "Byte position within the public limb window"],
        .slice byteOffset 0 3⟩,
      ⟨results, .shiftChain64 values ((localWord "byte_in_limb").scale 8) .left (some (wordAt (3 - q)))⟩]
    assertions := #[.equal byteOffset ((literal (8 * q)).xor (localWord "byte_in_limb"))]
    result := ⟨localWord "result_0", localWord "result_1", localWord "result_2", localWord "result_3"⟩ }

/-- Shift a whole EVM word right by 8*byteOffset, filling with zero.
The public limb offset is checked, and one variable mask serves all limbs. -/
def shiftRight (registerPrefix : String) (value : Word256)
    (byteOffset : Expr) (wholeWords : Fin 4) : Fragment := Id.run do
  let q := wholeWords.val
  let active := 4 - q
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  let values := value.toArray.extract q 4
  let results := (Array.range active).map (fun i => localName s!"result_{i}" s!"Positioned word limb {i}") ++
    #[localName "mask" "One mask shared by the active right-shift limbs"] ++
    (Array.range active).map (fun i => localName s!"retained_{i}" s!"Retained right-shift input limb {i}")
  let resultAt := fun position => if position < active then localWord s!"result_{position}" else literal 0
  return {
    instructions := #[
      ⟨#[localName "byte_in_limb" "Byte position within the public limb window"], .slice byteOffset 0 3⟩,
      ⟨results, .shiftChain64 values ((byteInLimb registerPrefix).scale 8) .right none⟩]
    assertions := #[.equal byteOffset ((literal (8 * q)).xor (byteInLimb registerPrefix))]
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

end ZkEvm.WordDsl.WordWindow
