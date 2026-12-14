import ZkEvm.EVM.Lowering.Shared

set_option autoImplicit false
namespace ZkEvm.EVM.Fault
open Lowering.Dispatch

abbrev Tag (byte : UInt8) := Fin (count (.opcode byte))

theorem has_target (byte : UInt8) :
    Nonempty (Tag byte) ↔ installed (.opcode byte) := by
  unfold Tag count
  split
  next live => exact ⟨fun _ => live, fun _ => ⟨0⟩⟩
  next absent => exact ⟨fun ⟨tag⟩ => Fin.elim0 tag, fun bad => False.elim (absent bad)⟩

set_option maxHeartbeats 2000000 in
theorem fits_byte (byte : UInt8) : count (.opcode byte) ≤ 9 := by
  have all : ∀ index : Fin 256, count (.opcode (UInt8.ofNat index.val)) ≤ 9 := by decide +kernel
  simpa using all byte.toFin

def high (byte : UInt8) (tag : Tag byte) : Byte :=
  ⟨tag.val, Nat.lt_of_lt_of_le tag.isLt (Nat.le_trans (fits_byte byte) (by decide))⟩

abbrev Label := Σ byte, Tag byte

def addressOf (label : Label) : Lowering.Dispatch.Address :=
  pack label.1.toFin (high label.1 label.2)

theorem unique_address : Function.Injective addressOf := by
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

/-- Keep recovery outside the entire guess space, including unused addresses. -/
def recoveryId : Fin 65537 := ⟨65536, by decide⟩

theorem disjoint (opcode guess : Byte) :
    Fin.castSucc (pack opcode guess) ≠ recoveryId := by
  intro same
  exact (Nat.ne_of_lt (pack opcode guess).isLt) (congrArg Fin.val same)

variable (byte : UInt8) (live : installed (.opcode byte))

def index (tag : Fin ((Ports.profile (.opcode byte)).done.length + 1))
    (present : installed (.opcode byte)) : Tag byte :=
  ⟨tag.val, by simp [count, present]⟩

def packed (present : installed (.opcode byte)) :
    DispatchTable (Claim Attempt) ((Ports.profile (.opcode byte)).done.length + 1) where
  fetch _ := byte.toFin
  opcode _ := byte.toFin
  conformation tag := high byte (index byte tag present)
  unique := by
    intro first second same
    have equal : (⟨byte, index byte first present⟩ : Label) =
        ⟨byte, index byte second present⟩ := unique_address same
    have sameTag : index byte first present = index byte second present := eq_of_heq (Sigma.mk.inj equal).2
    have equalVal := congrArg Fin.val sameTag
    exact Fin.ext equalVal

theorem packed_iff (crypto : Primitives) (claim : Claim Attempt) (outputs : List Slot) :
    (∃ guess, ((packed byte live).targets (client crypto (.opcode byte) live).family).table.accepts
      [⟨claim, guess⟩] outputs) ↔
      (client crypto (.opcode byte) live).family.table.accepts [claim] outputs :=
  (packed byte live).dispatch_iff _ (by intros; rfl) claim outputs

/-- The next byte has no optimistic destination precisely on the
pessimistic path. This check can be discharged by dispatch itself. -/
theorem next_byte (target : UInt8) (after : Registers) :
    needsRecovery (.ok (.inl (.opcode target), after)) = false ↔ Nonempty (Tag target) := by
  simp [needsRecovery, has_target]

end ZkEvm.EVM.Fault
