import ZkEvm.WordDsl.OpcodeSet

/-! One checked source for CODESIZE, PC, MSIZE, GAS and PUSH0.
Selectors are public-coefficient views of four opcode field powers, not
independent guessed flags. The PC subtraction is enabled only for PC; GAS
reads the already charged hot record through an after-bookkeeping slice.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.HotGetters
open StackStep

def source : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "hot_opcode" opcode #[0x38,0x58,0x59,0x5a,0x5f]
  let select := lookup.selector
  let before := lookup.instructions ++ #[
    instruction "pc_value" "Subtract one only when the selected getter is PC"
      (.sub64 (word "pc") (select 0x58) (some false)),
    instruction "paid_memory" "Paid memory extent in 32-byte words"
      (.slice (word "hot") 43 21),
    instruction "selected_code_size" "CODESIZE contribution to the pushed scalar"
      (.fieldMul (select 0x38) (word "code_size")),
    instruction "selected_pc" "PC contribution to the pushed scalar"
      (.fieldMul (select 0x58) (word "pc_value")),
    instruction "selected_memory_size" "MSIZE contribution in bytes"
      (.fieldMul (select 0x59) ((word "paid_memory").scale 32))]
  let after := #[
    instruction "remaining_gas" "Remaining gas after charging this getter"
      (.slice (word "hot_next") 0 32),
    instruction "selected_gas" "GAS contribution to the pushed scalar"
      (.fieldMul (select 0x5a) (word "remaining_gas"))]
  let result := ((word "selected_code_size").xor (word "selected_pc")).xor
    ((word "selected_memory_size").xor (word "selected_gas"))
  return StackStep.push
    "opcode_family_CODESIZE_0x38__PC_0x58__MSIZE_0x59__GAS_0x5A__PUSH0_0x5F_variant_1"
    opcode 2 {
      extraInputs := #[named "source_opcode" "Actual checked hot-getter opcode byte"]
      instructions := before
      afterBookkeeping := after
      assertions := lookup.assertions
      result := ⟨result,literal 0,literal 0,literal 0⟩ }

def components : Except String (Array Source) := do return #[← source]

end ZkEvm.WordDsl.HotGetters
