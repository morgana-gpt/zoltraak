import ZkEvm.WordDsl.StackStep

/-! BYTE has an in-range body and a zero-result body for indices at least 32.
The first body reads one authenticated 256-bit word with CodeByte. Reversing
its five-bit byte index is affine XOR with 31, matching EVM big-endian indexing.
The second body proves its domain with a word comparison, without scanning bits.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Byte
open StackStep

def inRange : Source :=
  binary "opcode_BYTE_0x1A_in_range" (literal 0x1a) (literal 3) {
    instructions := #[instruction "selected_byte" "EVM byte selected from the second stack value"
      (.codeByte (Word256.ofPrefix "stack_lower").toArray ((word "stack_top_0").xor (literal 31)))]
    assertions := #[.equal (word "stack_top_1") (literal 0),
      .equal (word "stack_top_2") (literal 0), .equal (word "stack_top_3") (literal 0)]
    result := ⟨word "selected_byte", literal 0, literal 0, literal 0⟩ }

def outOfRange : Source :=
  binary "opcode_BYTE_0x1A_out_of_range" (literal 0x1a) (literal 3) {
    instructions := #[instruction "index_below_32" "Canonical flag identifying the other BYTE body"
      (.lessThan (Word256.ofPrefix "stack_top").toArray #[literal 32, literal 0, literal 0, literal 0])]
    assertions := #[.equal (word "index_below_32") (literal 0)]
    result := Word256.zero }

def components : Array Source := #[inRange, outOfRange]

end ZkEvm.WordDsl.Byte
