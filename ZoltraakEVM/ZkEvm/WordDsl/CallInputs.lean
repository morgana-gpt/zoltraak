import ZkEvm.WordDsl.CallProtocol
import ZkEvm.WordDsl.StorageContext

/-! Named logical fields shared by zero-value CALL packet readers. These
source expressions bind the complete payload; no physical input
layout is inferred and explicit value/failure coordinates are literal zero.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallInputs
open StackStep
open JournalProtocol (Owner160)

def target : Owner160 :=
  ⟨word "target_low",word "target_middle",word "target_high"⟩

def zeroValuePacket : CallProtocol.Prepared := {
  run := word "run",callTicket := word "call_ticket",clock := word "clock",
  opcode := word "source_opcode",parentFrame := word "parent_frame",
  parentCode := word "parent_code",parentPC := word "parent_pc",parentHot := word "parent_hot",
  parentCodeSize := word "parent_code_size",parentDispatch := word "parent_dispatch",
  storageContext := StorageContext.payload,target,
  requestedGas := word "requested_gas",explicitValue := Word256.zero,
  inputOffset := word "input_offset",inputLength := word "input_length",
  outputOffset := word "output_offset",outputLength := word "output_length",failed := literal 0 }

def zeroValueInputs : Array NamedWord := #[
  named "run" "Execution identifier",
  named "call_ticket" "Original CALL timestamp identifying this invocation",
  named "clock" "Actual packet-phase timestamp",
  named "source_opcode" "Checked zero-explicit-value CALL-family opcode",
  named "parent_frame" "Suspended parent's stack/RAM/cold owner",
  named "parent_code" "Suspended parent's immutable-code owner",
  named "parent_pc" "Cached parent successor PC",
  named "parent_hot" "Packed parent remaining gas (32 bits), reserved height (11 bits), paid extent (21 bits)",
  named "parent_code_size" "Parent's semantic code length",
  named "parent_dispatch" "Cached parent successor byte or shared fault 65536"] ++
  StorageContext.payloadInputs ++ #[
  named "target_low" "Target address bits zero through 63",
  named "target_middle" "Target address bits 64 through 127",
  named "target_high" "Target address bits 128 through 159",
  named "requested_gas" "Exact 33-bit requested-gas view from preparation",
  named "input_offset" "Admitted calldata byte offset in parent RAM; zero for an empty range",
  named "input_length" "Admitted calldata byte length",
  named "output_offset" "Admitted parent output-range byte offset; zero for an empty range",
  named "output_length" "Admitted parent output capacity"]

end ZkEvm.WordDsl.CallInputs
