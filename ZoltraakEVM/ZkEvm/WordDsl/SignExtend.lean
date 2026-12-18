import ZkEvm.WordDsl.StackStep

/-! SIGNEXTEND groups its byte index into four public limb windows. A shared
CodeByte read supplies the sign; one mask, one conjunction and one field
product extend the selected limb. Other limbs are affine unchanged/fill views.
Indices at least 32 have a separate unchanged-result body.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.SignExtend
open StackStep

private def boundedBody (offset : Fin 4) : Body := Id.run do
  let q := offset.val
  let signFill := (word "extension_sign").scale (2 ^ 64 - 1)
  let resultAt := fun position =>
    if position < q then word s!"stack_lower_{position}"
    else if position = q then
      ((word "extension_retained").xor signFill).xor (word "extension_signed_mask")
    else signFill
  return {
    instructions := #[
      instruction "extension_byte_in_limb" "Byte index inside the selected 64-bit limb"
        (.slice (word "stack_top_0") 0 3),
      instruction "extension_byte" "Byte carrying the requested sign bit"
        (.codeByte (Word256.ofPrefix "stack_lower").toArray (word "stack_top_0")),
      instruction "extension_sign" "Canonical sign bit from the selected byte"
        (.slice (word "extension_byte") 7 1),
      instruction "extension_mask" "Mask including the selected sign byte"
        (.mask64 (((word "extension_byte_in_limb").xor (literal 7)).scale 8) .leftRetained),
      instruction "extension_retained" "Selected limb below and including its sign bit"
        (.and64 (word s!"stack_lower_{q}") (word "extension_mask")),
      instruction "extension_signed_mask" "Mask selected by the canonical sign flag"
        (.fieldMul (word "extension_sign") (word "extension_mask"))]
    assertions := #[
      .equal (word "stack_top_0") ((literal (8 * q)).xor (word "extension_byte_in_limb")),
      .equal (word "stack_top_1") (literal 0), .equal (word "stack_top_2") (literal 0),
      .equal (word "stack_top_3") (literal 0)]
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

def bounded (offset : Fin 4) : Source :=
  binary s!"opcode_SIGNEXTEND_0x0B_word_{offset.val}" (literal 0x0b) (literal 5)
    (boundedBody offset)

def outOfRange : Source :=
  binary "opcode_SIGNEXTEND_0x0B_out_of_range" (literal 0x0b) (literal 5) {
    instructions := #[instruction "extension_below_32"
      "Canonical flag identifying the bounded extension bodies"
      (.lessThan (Word256.ofPrefix "stack_top").toArray #[literal 32, literal 0, literal 0, literal 0])]
    assertions := #[.equal (word "extension_below_32") (literal 0)]
    result := Word256.ofPrefix "stack_lower" }

def components : Array Source :=
  (#[(0 : Fin 4), 1, 2, 3]).map bounded |>.push outOfRange

end ZkEvm.WordDsl.SignExtend
