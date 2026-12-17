import Std

/-! Arithmetic facts for the existing gas32/height11/memory21 hot carrier.
The encoding is integer bit concatenation, not arbitrary F64 multiplication.
These facts support the packed ADD/SUB lowering; they are not its complete
chiplet-to-source correctness theorem.
-/
set_option autoImplicit false
namespace ZkEvm.Experimental.PackedControl

def pack (gas height memory : Nat) : Nat := gas + 2 ^ 32 * height + 2 ^ 43 * memory

def Canonical (gas height memory : Nat) : Prop :=
  gas < 2 ^ 32 ∧ height < 2 ^ 11 ∧ memory < 2 ^ 21

theorem pack_bound {gas height memory : Nat} (canonical : Canonical gas height memory) :
    pack gas height memory < 2 ^ 64 := by
  unfold Canonical at canonical
  unfold pack
  omega

theorem decode_pack {gas height memory : Nat} (canonical : Canonical gas height memory) :
    pack gas height memory % 2 ^ 32 = gas ∧
    (pack gas height memory / 2 ^ 32) % 2 ^ 11 = height ∧
    pack gas height memory / 2 ^ 43 = memory := by
  unfold Canonical at canonical
  unfold pack
  omega

theorem pack_injective {firstGas firstHeight firstMemory secondGas secondHeight secondMemory : Nat}
    (first : Canonical firstGas firstHeight firstMemory)
    (second : Canonical secondGas secondHeight secondMemory)
    (same : pack firstGas firstHeight firstMemory = pack secondGas secondHeight secondMemory) :
    firstGas = secondGas ∧ firstHeight = secondHeight ∧ firstMemory = secondMemory := by
  have left := decode_pack first
  have right := decode_pack second
  rw [same] at left
  omega

/-- One whole-carrier subtraction performs both scalar updates when neither
field borrows across its boundary. The runtime carry taps enforce those facts. -/
theorem charged_pop {gas height memory : Nat} (funded : 3 ≤ gas) (nonempty : 1 ≤ height) :
    pack gas height memory - (3 + 2 ^ 32) = pack (gas - 3) (height - 1) memory := by
  unfold pack
  omega

end ZkEvm.Experimental.PackedControl
