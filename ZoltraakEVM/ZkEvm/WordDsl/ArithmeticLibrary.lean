import ZkEvm.WordDsl.Arithmetic
import ZkEvm.WordDsl.Bitwise
import ZkEvm.WordDsl.Comparison
import ZkEvm.WordDsl.Byte
import ZkEvm.WordDsl.Shifts
import ZkEvm.WordDsl.SignExtend

/-! Direct source catalogue for the 17 non-heavy arithmetic, bitwise and
index opcodes. Every conformation has explicit domain assertions. Integer
MUL/DIV/MOD/EXP and modular accelerators are separate unfinished work.
-/
namespace ZkEvm.WordDsl.ArithmeticLibrary

def components : Array Source :=
  Arithmetic.components ++ Bitwise.components ++ Comparison.components ++
    Byte.components ++ Shifts.components ++ SignExtend.components

end ZkEvm.WordDsl.ArithmeticLibrary
