import ZkEvm.WordDsl.Type2Header
import ZkEvm.WordDsl.HeaderCountedData

/-! Bind the actual type-2 data byte view to counted fee/gas arithmetic.

The RLP receipt owns the data start/length and request clock. The private count
job then consumes actual immutable-input histories; its completion is consumed
by HeaderCountedData. Other scalar fields and access-list counts remain explicit
logical inputs until their own byte-decoding producers are implemented.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2CountedData
open StackStep

private def readName (name : String) : String :=
  if name = "next_clock" then "clock"
  else if name = "data_start" then "source_start"
  else if name = "data_length" then "total_length"
  else s!"read_{name}"

def scalarInputs : Array NamedWord := TransactionHeader.arithmetic.inputs.filter (fun input =>
  input.name != "data_zero_bytes" && input.name != "data_nonzero_bytes" && input.name != "is_creation")

/-- Only documented logical scalar/context arguments are exposed. RLP views,
actual count values and helper results remain authenticated private advice.
-/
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
    name := "helper_type2_header_counted_data"
    inputs := scalarInputs ++ #[
      named "run" "Execution owning the actual count request",
      named "count_ticket" "Unique count-job identity owned by this caller",
      named "input_owner" "Admitted immutable-input owner of the original signed envelope",
      named "envelope_end" "Exact original signed-envelope byte length",
      named "base_clock" "Actual type-byte timestamp preceding all item reads"] ++
      parsed.outputs.map (fun output =>
        named (readName output.name) s!"Bound RLP return: {output.role}") ++
      arithmetic.outputs.map (fun output =>
        named s!"checked_{output.name}" s!"Bound counted-header return: {output.role}")
    instructions := #[], assertions := #[]
    outputs := arithmetic.outputs.map (fun output =>
      ⟨output.name, output.role, word s!"checked_{output.name}"⟩)
    receives := #[]
    sends := #[InputByteCount.request (word "clock") (word "total_length")]
    callable := some ⟨"type2_header_counted_data", arguments⟩
    returns := checkedResults
    calls := #[
      ⟨"type2_header_sequence", Type2Header.arguments (word "input_owner")
        (word "envelope_end") (word "base_clock"), parsedResults⟩,
      ⟨"transaction_header_counted_data", headerArguments ++
        #[word "run", word "count_ticket", word "input_owner", word "source_start", word "total_length"],
        checkedResults⟩] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.Type2CountedData
