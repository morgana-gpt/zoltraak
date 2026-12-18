import ZkEvm.WordDsl.TransactionHeader
import ZkEvm.WordDsl.InputByteCount

/-! Bind actual readonly-byte counts to the existing header arithmetic.
The caller supplies decoded scalar header fields and an admitted byte view;
neither RLP positions nor signatures/accounts are authenticated by this bridge.
The private count completion and actual arithmetic receipt are both consumed.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.HeaderCountedData
open StackStep

def source : Source := Id.run do
  let arithmetic := TransactionHeader.arithmetic
  let headerInputs := arithmetic.inputs.filter (fun input =>
    input.name != "data_zero_bytes" && input.name != "data_nonzero_bytes")
  let viewInputs := #[
    named "run" "Execution owning the actual immutable-input count job",
    named "count_ticket" "Actual count-job identity issued by the caller",
    named "clock" "Completion timestamp received from the actual count job",
    named "input_owner" "Actual immutable-input owner selected by the header decoder",
    named "source_start" "Actual complete byte start selected by the decoder",
    named "total_length" "Actual complete selected data length"]
  let resultInputs := arithmetic.outputs.map (fun output =>
    named s!"checked_{output.name}" s!"Actual arithmetic return: {output.role}")
  let resultValues := arithmetic.outputs.map (fun output => word s!"checked_{output.name}")
  let viewArguments := #[word "run",word "count_ticket",word "input_owner",
    word "source_start",word "total_length"]
  return {
    name := "helper_transaction_header_counted_data"
    inputs := headerInputs ++ viewInputs ++ #[
      named "data_zero_bytes" "Zero-byte count bound by the actual private completion",
      named "data_nonzero_bytes" "Nonzero-byte count bound by the actual private completion"] ++ resultInputs
    instructions := #[]
    assertions := #[.equal (word "checked_calldata_length") (word "total_length")]
    outputs := arithmetic.outputs.map (fun output =>
      ⟨output.name,output.role,word s!"checked_{output.name}"⟩)
    receives := #[InputByteCount.completion (word "clock") (word "total_length")
      (word "data_zero_bytes") (word "data_nonzero_bytes")]
    sends := #[]
    callable := some ⟨"transaction_header_counted_data",
      headerInputs.map (fun input => word input.name) ++ viewArguments⟩
    returns := resultValues
    calls := #[⟨"transaction_header_fee_gas",
      arithmetic.inputs.map (fun input => word input.name), resultValues⟩] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.HeaderCountedData
