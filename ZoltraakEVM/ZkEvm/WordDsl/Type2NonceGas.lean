import ZkEvm.WordDsl.Type2CountedData
import ZkEvm.WordDsl.InputUInt64

/-! Remove independent nonce/gas advice from counted type-2 arithmetic.
RLP identifies the actual canonical byte views. Two explicit bounded input
readers decode their complete values before the count request is issued.
Other scalar values, access-list counts and signature/state remain separate.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2NonceGas
open StackStep

private def readName (name : String) : String :=
  if name = "next_clock" then "parsed_clock_next"
  else if name = "data_start" then "source_start"
  else if name = "data_length" then "total_length"
  else s!"read_{name}"

def scalarInputs : Array NamedWord := Type2CountedData.scalarInputs.filter (fun input =>
  input.name != "nonce" && input.name != "gas_limit")

def arguments : Array Expr := scalarInputs.map (fun input => word input.name) ++
  #[word "run", word "count_ticket", word "input_owner", word "envelope_end", word "base_clock"]

def source : Source := Id.run do
  let arithmetic := TransactionHeader.arithmetic
  let parsed := Type2Header.sequence
  let parsedResults := parsed.outputs.map (fun output => word (readName output.name))
  let checkedResults := arithmetic.outputs.map (fun output => word s!"checked_{output.name}")
  let headerArguments := arithmetic.inputs.filter (fun input =>
      input.name != "data_zero_bytes" && input.name != "data_nonzero_bytes") |>.map (fun input =>
        if input.name = "is_creation" then word "read_is_creation" else word input.name)
  return {
    name := "helper_type2_nonce_gas_counted_data"
    inputs := scalarInputs ++ #[
      named "run" "Execution owning the actual count request",
      named "count_ticket" "Unique count-job identity owned by this caller",
      named "input_owner" "Admitted immutable-input owner of the signed envelope",
      named "envelope_end" "Exact original signed-envelope byte length",
      named "base_clock" "Actual type-byte timestamp before all item and integer reads"] ++
      parsed.outputs.map (fun output =>
        named (readName output.name) s!"Bound canonical RLP return: {output.role}") ++ #[
      named "nonce_clock_next" "Actual next clock after the nonce-byte read",
      named "nonce" "Full unsigned nonce bound by the actual byte-view receipt",
      named "clock" "Actual next clock after the gas-limit byte read; owns the count request",
      named "gas_limit" "Full unsigned gas limit bound by the actual byte-view receipt"] ++
      arithmetic.outputs.map (fun output =>
        named s!"checked_{output.name}" s!"Bound counted-header return: {output.role}")
    instructions := #[], assertions := #[]
    outputs := arithmetic.outputs.map (fun output =>
      ⟨output.name, output.role, word s!"checked_{output.name}"⟩)
    receives := #[]
    sends := #[InputByteCount.request (word "clock") (word "total_length")]
    callable := some ⟨"type2_nonce_gas_counted_data", arguments⟩
    returns := checkedResults
    calls := #[
      ⟨"type2_header_sequence", Type2Header.arguments (word "input_owner")
        (word "envelope_end") (word "base_clock"), parsedResults⟩,
      ⟨"input_uint64_view", InputUInt64.arguments (word "input_owner") (word "envelope_end")
        (word "read_nonce_start") (word "read_nonce_length") (word "parsed_clock_next"),
        #[word "nonce_clock_next", word "nonce"]⟩,
      ⟨"input_uint64_view", InputUInt64.arguments (word "input_owner") (word "envelope_end")
        (word "read_gas_start") (word "read_gas_length") (word "nonce_clock_next"),
        #[word "clock", word "gas_limit"]⟩,
      ⟨"transaction_header_counted_data", headerArguments ++
        #[word "run", word "count_ticket", word "input_owner", word "source_start", word "total_length"],
        checkedResults⟩] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.Type2NonceGas
