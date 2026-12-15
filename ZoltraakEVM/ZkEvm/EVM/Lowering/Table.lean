import ZkEvm.EVM.Lowering.OneShot
import ZkEvm.EVM.Lowering.Families
import ZkEvm.EVM.Lowering.FramePorts
import ZkEvm.Lowering.Dispatch

/-! One fixed-arity conformation per reserved transcript width. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Ports

def opcodeProfile (opcode : Nat) : Profile :=
  match opcode with
  | 0x00 => stopProfile
  | 0x20 => ⟨[5], [1,2,4]⟩
  | 0x31 | 0x3b | 0x3f => ⟨[4], [1,2,3]⟩
  | 0x37 | 0x39 | 0x3c | 0x3e | 0x5e => copyProfile opcode
  | 0x51 | 0x52 | 0x53 => memoryProfile opcode
  | 0x54 | 0x55 | 0x5c | 0x5d => storageProfile opcode
  | 0xf0 | 0xf5 => creationProfile
  | 0xf1 | 0xf2 | 0xf4 | 0xfa => callProfile
  | 0xf3 => returnProfile
  | 0xfd => revertProfile
  | 0xff => destroyProfile
  | _ =>
    if opcode ≤ 0x0b || (0x10 ≤ opcode && opcode ≤ 0x1e) then arithmeticProfile opcode
    else if 0x30 ≤ opcode && opcode ≤ 0x4a then environmentProfile opcode
    else if 0x50 ≤ opcode && opcode ≤ 0x9f then stackProfile opcode
    else if 0xa0 ≤ opcode && opcode ≤ 0xa4 then
      let count := opcode - 0xa0
      ⟨[5+count], (List.range (3+count)).map (· + 1)⟩
    else ⟨[], [0]⟩

set_option maxHeartbeats 1200000 in
theorem opcode_ports (crypto : Primitives) (opcode : Nat) :
    Has (opcodeBody crypto opcode) (opcodeProfile opcode) := by
  unfold opcodeBody
  split
  · exact stop_ports
  · exact hash_ports
  · apply external_ports
  · apply external_ports
  · apply external_ports
  · apply copy_ports; decide
  · apply copy_ports; decide
  · apply copy_ports; decide
  · apply copy_ports; decide
  · apply copy_ports; decide
  · apply memory_ports
  · apply memory_ports
  · apply memory_ports
  · apply storage_ports
  · apply storage_ports
  · apply storage_ports
  · apply storage_ports
  · apply creation_ports
  · apply creation_ports
  · apply call_ports
  · apply call_ports
  · apply call_ports
  · apply call_ports
  · apply return_ports
  · exact revert_ports
  · exact destroy_ports
  simp only [opcodeProfile, *]
  split
  · apply arithmetic_ports
  split
  · apply environment_ports
  split
  · apply stack_ports
  split
  · apply log_ports; simp_all
  · exact failure ()

def profile : Dispatch → Profile
  | .entry => ⟨[1], []⟩
  | .opcode byte => opcodeProfile byte.toNat
  | .native _ => nativeProfile

theorem dispatch_ports (crypto : Primitives) (dispatch : Dispatch) :
    Has (dispatchBody crypto dispatch) (profile dispatch) := by
  cases dispatch with
  | entry => exact fetch_step
  | opcode byte => exact opcode_ports crypto byte.toNat
  | native target => exact native_ports target

def witness (crypto : Primitives) (dispatch : Dispatch) : Witness crypto dispatch Empty :=
  (choice crypto dispatch (profile dispatch)).implement _ (valid (dispatch_ports crypto dispatch)) Unit

theorem one_visit (crypto : Primitives) (dispatch : Dispatch)
    (claim : Lowering.Judgment Registers Output Unit) (packets : List (Lowering.Packet Reply Unit))
    (visits : List (witness crypto dispatch).table.Visit)
    (accepted : (witness crypto dispatch).table.realizes [claim] packets visits) :
    visits.length = 1 := by
  have length := accepted.2.1.length_eq
  change (visits.flatMap fun visit => [visit.2.1]).length = 1 at length
  suffices same : (visits.flatMap fun visit => [visit.2.1]).length = visits.length by
    exact same.symm.trans length
  clear length accepted
  induction visits <;> simp_all

theorem accepts_iff (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) :
    Accepts crypto input result finalState ↔
      ∃ units, Run (splitStep (Private := fun _ => Empty) (witness crypto))
        (.inl input.entry, input.store) units (.inr result, finalState) :=
  split_iff (Private := fun _ => Empty) (witness crypto) input result finalState

set_option maxHeartbeats 4000000 in
private theorem byteWidths : ∀ byte : Fin 256,
    ((opcodeProfile byte.val).widths.all (· ≤ 19)) = true := by decide +kernel

theorem profile_limit (dispatch : Dispatch) : ((profile dispatch).widths.all (· ≤ 19)) = true := by
  cases dispatch with
  | entry => rfl
  | native target => rfl
  | opcode byte => exact byteWidths ⟨byte.toNat, byte.toNat_lt⟩

end ZkEvm.EVM.Ports
