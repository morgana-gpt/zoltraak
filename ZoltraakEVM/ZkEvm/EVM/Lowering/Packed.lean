import ZkEvm.EVM.Lowering.Table

set_option autoImplicit false
namespace ZkEvm.EVM.Ports
open Lowering.Dispatch

abbrev Tag (byte : UInt8) := Fin (opcodeProfile byte.toNat).widths.length
abbrev Claim := Lowering.Judgment Registers Output Unit

set_option maxHeartbeats 2000000 in
theorem fits_byte (byte : UInt8) : (opcodeProfile byte.toNat).widths.length ≤ 17 := by
  have all : ∀ index : Fin 256, (opcodeProfile index.val).widths.length ≤ 17 := by decide +kernel
  exact all byte.toFin

def high (byte : UInt8) (tag : Tag byte) : Byte :=
  ⟨tag.val, Nat.lt_of_lt_of_le tag.isLt (Nat.le_trans (fits_byte byte) (by decide))⟩

theorem unique_address : Function.Injective fun installed : Σ byte, Tag byte =>
    pack installed.1.toFin (high installed.1 installed.2) := by
  rintro ⟨left, first⟩ ⟨right, second⟩ same
  have low := (bytes left.toFin (high left first)).1.symm.trans
    ((congrArg (fun address : Lowering.Dispatch.Address => address.val % 256) same).trans
      (bytes right.toFin (high right second)).1)
  have equal : left = right := UInt8.toNat_inj.mp low
  subst right
  have upper := (bytes left.toFin (high left first)).2.symm.trans
    ((congrArg (fun address : Lowering.Dispatch.Address => address.val / 256) same).trans
      (bytes left.toFin (high left second)).2)
  cases (show first = second from Fin.ext upper)
  rfl

/-- Specialize the low byte to the dispatch already selected by the caller.
All 256 guesses are reserved by the layout, including absent tags. -/
def packed (byte : UInt8) : DispatchTable Claim (opcodeProfile byte.toNat).widths.length where
  fetch _ := byte.toFin
  opcode _ := byte.toFin
  conformation := high byte
  unique := by
    intro first second same
    have equal : (Sigma.mk byte first : Σ b, Tag b) = ⟨byte, second⟩ := unique_address same
    exact eq_of_heq (Sigma.mk.inj equal).2

theorem packed_iff (crypto : Primitives) (byte : UInt8) (claim : Claim)
    (outputs : List (Lowering.Packet Reply Unit)) :
    (∃ guess, ((packed byte).targets
      ((choice crypto (.opcode byte) (opcodeProfile byte.toNat)).family Unit)).table.accepts
        [⟨claim, guess⟩] outputs) ↔
      (witness crypto (.opcode byte)).table.accepts [claim] outputs :=
  (packed byte).dispatch_iff _ (by intros; rfl) claim outputs

end ZkEvm.EVM.Ports
