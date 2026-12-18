import ZkEvm.WordDsl.PackedArithmetic

/-! Direct modular ADD and SUB sources. The shared constructors already use
four 64-bit limbs, derived internal carry links and one unnamed final carry.
Heavy integer accelerators are separate work; no semantic predicate stands in
for multiplication, division or exponentiation here.
-/
namespace ZkEvm.WordDsl.Arithmetic

def components : Array Source :=
  #[PackedArithmetic.source .add, PackedArithmetic.source .sub]

end ZkEvm.WordDsl.Arithmetic
