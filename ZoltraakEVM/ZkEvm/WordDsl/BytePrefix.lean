import ZkEvm.WordDsl.WordWindow

/-! Reusable first-byte masks. The result has its first min(count,32) bytes
set in big-endian byte order. Four canonical threshold flags select complete
limbs; one variable mask supplies the partial limb. No count conformation is
needed, including count=0 and count=32.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.BytePrefix
open StackStep

def fragment (registerPrefix : String) (count : Expr) : WordWindow.Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  let full := fun rank => if rank = 0 then literal 1 else
    (literal 1).xor (localWord s!"below_{rank}")
  let mut instructions := #[
    ⟨#[localName "byte_in_limb" "Residual byte count modulo eight"], .slice count 0 3⟩,
    ⟨#[localName "low_mask" "Complement of the shared partial-byte prefix mask"],
      .mask64 ((localWord "byte_in_limb").scale 8) .leftRetained⟩]
  for rank in [1:5] do
    instructions := instructions.push ⟨#[localName s!"below_{rank}" s!"Canonical count < {8 * rank} flag"],
      .lessThan #[count] #[literal (8 * rank)]⟩
  for rank in [:4] do
    instructions := instructions.push ⟨#[localName s!"partial_{rank}" s!"Partial prefix at byte-limb rank {rank}"],
      .fieldMul ((full rank).xor (full (rank + 1))) ((localWord "low_mask").xor (literal (2 ^ 64 - 1)))⟩
  let resultAt := fun position =>
    let rank := 3 - position
    ((full (rank + 1)).scale (2 ^ 64 - 1)).xor (localWord s!"partial_{rank}")
  return { instructions, assertions := #[], result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

/-- A prefix mask for a count explicitly checked in 0..32. This form uses
three bit projections and one Boolean product instead of four 64-bit
comparison differences. It preserves the unrestricted saturating fragment.
-/
def boundedFragment (registerPrefix : String) (count : Expr) : WordWindow.Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  let q0 := localWord "whole_bit_0"
  let q1 := localWord "whole_bit_1"
  let q2 := localWord "whole_bit_2"
  let product := localWord "whole_product"
  let fullFlags := #[literal 1, ((q0.xor q1).xor product).xor q2,
    q1.xor q2, product.xor q2, q2]
  let full := fun rank => fullFlags[rank]?.getD (literal 0)
  let mut instructions := #[
    ⟨#[localName "byte_in_limb" "Residual byte count modulo eight"], .slice count 0 3⟩,
    ⟨#[localName "whole_bit_0" "Bit three of the checked byte count"], .slice count 3 1⟩,
    ⟨#[localName "whole_bit_1" "Bit four of the checked byte count"], .slice count 4 1⟩,
    ⟨#[localName "whole_bit_2" "Bit five; allowed only for the complete 32-byte prefix"], .slice count 5 1⟩,
    ⟨#[localName "whole_product" "Canonical conjunction of the two low whole-limb bits"], .fieldMul q0 q1⟩,
    ⟨#[localName "low_mask" "Complement of the shared partial-byte prefix mask"],
      .mask64 ((localWord "byte_in_limb").scale 8) .leftRetained⟩]
  for rank in [:4] do
    instructions := instructions.push ⟨#[localName s!"partial_{rank}" s!"Partial prefix at byte-limb rank {rank}"],
      .fieldMul ((full rank).xor (full (rank + 1))) ((localWord "low_mask").xor (literal (2 ^ 64 - 1)))⟩
  let resultAt := fun position =>
    let rank := 3 - position
    ((full (rank + 1)).scale (2 ^ 64 - 1)).xor (localWord s!"partial_{rank}")
  return {
    instructions
    assertions := #[.range count 6, .fieldMul q2 (count.xor (q2.scale 32)) (literal 0)]
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

end ZkEvm.WordDsl.BytePrefix
