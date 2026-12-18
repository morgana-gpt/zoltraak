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

end ZkEvm.WordDsl.WordWindow
