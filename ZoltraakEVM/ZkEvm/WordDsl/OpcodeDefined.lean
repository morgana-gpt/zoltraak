import ZkEvm.WordDsl.StackStep

/-! The project fork's complete defined-opcode set, independently of which
families have already been rewritten. It matches the ranges and explicit
cases of EVM.Ports.opcodeProfile: 149 bytes, including CLZ at 0x1E. A bitmap
lookup uses the same little-endian CodeByte convention as its word ports:
bit n denotes opcode n; byte n/8 is shifted by n mod 8.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.OpcodeDefined
open StackStep

def definedBytes : Array Nat :=
  (Array.range 12) ++ ((Array.range 15).map (· + 0x10)) ++ #[0x20] ++
    ((Array.range 27).map (· + 0x30)) ++ ((Array.range 80).map (· + 0x50)) ++
    ((Array.range 5).map (· + 0xa0)) ++ #[0xf0,0xf1,0xf2,0xf3,0xf4,0xf5,0xfa,0xfd,0xff]

private def bitmap : Nat := definedBytes.foldl (fun bits opcode => bits + 2 ^ opcode) 0

structure Fragment where
  instructions : Array Instruction
  assertions : Array Assertion
  isDefined : Expr

def fragment (registerPrefix : String) (byte : Expr) : Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  let words := (Array.range 4).map fun limb => literal ((bitmap / 2 ^ (64 * limb)) % 2 ^ 64)
  let index := (byte.xor (localWord "bit_in_byte")).scale (inverseBasisPower 3)
  return {
    instructions := #[
      ⟨#[localName "bit_in_byte" "Low three opcode bits, selecting a bit in the bitmap byte"], .slice byte 0 3⟩,
      ⟨#[localName "bitmap_byte" "Public defined-opcode bitmap byte at opcode divided by eight"], .codeByte words index⟩,
      Instruction.shift64
        (localName "shifted" "Selected bitmap byte shifted to its queried bit")
        (localName "mask" "Low-prefix mask for the bounded bitmap-byte shift")
        (localName "retained" "Retained bitmap-byte bits")
        (localWord "bitmap_byte") (localWord "bit_in_byte") .right,
      ⟨#[localName "defined" "Canonical defined-opcode membership bit"], .slice (localWord "shifted") 0 1⟩]
    assertions := #[.range byte 8]
    isDefined := localWord "defined" }

end ZkEvm.WordDsl.OpcodeDefined
