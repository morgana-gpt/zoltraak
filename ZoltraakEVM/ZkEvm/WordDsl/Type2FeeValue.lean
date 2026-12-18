import ZkEvm.WordDsl.Type2NonceGas
import ZkEvm.WordDsl.InputUInt256

/-! Bind complete type-2 prices, amount and chain identifier to actual bytes.

Nonce/gas keep their bounded scalar reader. One shared full-word view reader
supplies priority, maximum fee, amount and chain. The type-2 authorization
count is literal zero. Expected chain is explicit caller context, not an
authenticated block-configuration claim. No signature or prepayment is added.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2FeeValue
open StackStep

private def readName (name : String) : String :=
  if name = "next_clock" then "parsed_clock_next"
  else if name = "data_start" then "source_start"
  else if name = "data_length" then "total_length"
  else s!"read_{name}"

def scalarInputs : Array NamedWord := Id.run do
  let priceNames := (Array.range 4).flatMap (fun index =>
    #[s!"fee_cap_{index}", s!"priority_cap_{index}"])
  return Type2NonceGas.scalarInputs.filter (fun input =>
    input.name != "authorization_count" && !(priceNames.contains input.name))

def arguments : Array Expr := scalarInputs.map (fun input => word input.name) ++
  (Word256.ofPrefix "expected_chain_id").toArray ++
  #[word "run", word "count_ticket", word "input_owner", word "envelope_end", word "base_clock"]

def source : Source := Id.run do
  let arithmetic := TransactionHeader.arithmetic
  let parsed := Type2Header.sequence
  let checkedResults := arithmetic.outputs.map (fun output => word s!"checked_{output.name}")
  let decodedValue := Word256.ofPrefix "decoded_value"
  let decodedChain := Word256.ofPrefix "decoded_chain"
  let expectedChain := Word256.ofPrefix "expected_chain_id"
  let headerArguments := arithmetic.inputs.filter (fun input =>
      input.name != "data_zero_bytes" && input.name != "data_nonzero_bytes") |>.map (fun input =>
        if input.name = "is_creation" then word "read_is_creation"
        else if input.name = "authorization_count" then literal 0
        else word input.name)
  return {
    name := "helper_type2_fee_value_counted_data"
    inputs := scalarInputs ++
      limbInputs "expected_chain_id" "Expected chain identifier from explicit caller context; authentication remains external" ++ #[
      named "run" "Execution owning the actual count request",
      named "count_ticket" "Unique count-job identity owned by this caller",
      named "input_owner" "Admitted immutable-input owner of the signed envelope",
      named "envelope_end" "Exact original signed-envelope byte length",
      named "base_clock" "Actual type-byte timestamp before all field reads"] ++
      parsed.outputs.map (fun output =>
        named (readName output.name) s!"Bound canonical RLP return: {output.role}") ++ #[
      named "nonce_clock_next" "Actual next clock after the nonce read",
      named "nonce" "Complete nonce bound by its actual byte-view receipt",
      named "gas_clock_next" "Actual next clock after the gas-limit read",
      named "gas_limit" "Complete gas limit bound by its actual byte-view receipt",
      named "priority_clock_next" "Actual next clock after the priority-fee read"] ++
      limbInputs "priority_cap" "Complete maximum priority fee bound by its actual byte-view receipt" ++
      #[named "fee_clock_next" "Actual next clock after the maximum-fee read"] ++
      limbInputs "fee_cap" "Complete maximum fee bound by its actual byte-view receipt" ++
      #[named "value_clock_next" "Actual next clock after the amount read"] ++
      limbInputs "decoded_value" "Complete transaction amount bound by its actual byte-view receipt" ++
      #[named "clock" "Actual next clock after chain decoding; owns the data-count request"] ++
      limbInputs "decoded_chain" "Complete chain identifier bound by its actual byte-view receipt" ++
      arithmetic.outputs.map (fun output =>
        named s!"checked_{output.name}" s!"Bound counted-header return: {output.role}")
    instructions := #[]
    assertions := decodedChain.toArray.mapIdx (fun index value =>
      Assertion.equal value (expectedChain.toArray[index]?.getD (literal 0)))
    outputs := arithmetic.outputs.map (fun output =>
      ⟨output.name, output.role, word s!"checked_{output.name}"⟩) ++
      decodedValue.toArray.mapIdx (fun index value =>
        ⟨s!"value_limb_{index}", "Actual transaction amount, little-endian limb", value⟩) ++
      decodedChain.toArray.mapIdx (fun index value =>
        ⟨s!"chain_limb_{index}", "Actual chain identifier, little-endian limb", value⟩)
    receives := #[]
    sends := #[InputByteCount.request (word "clock") (word "total_length")]
    callable := some ⟨"type2_fee_value_counted_data", arguments⟩
    returns := checkedResults ++ decodedValue.toArray ++ decodedChain.toArray
    calls := #[
      ⟨"type2_header_sequence", Type2Header.arguments (word "input_owner")
        (word "envelope_end") (word "base_clock"), parsed.outputs.map (fun output => word (readName output.name))⟩,
      ⟨"input_uint64_view", InputUInt64.arguments (word "input_owner") (word "envelope_end")
        (word "read_nonce_start") (word "read_nonce_length") (word "parsed_clock_next"),
        #[word "nonce_clock_next", word "nonce"]⟩,
      ⟨"input_uint64_view", InputUInt64.arguments (word "input_owner") (word "envelope_end")
        (word "read_gas_start") (word "read_gas_length") (word "nonce_clock_next"),
        #[word "gas_clock_next", word "gas_limit"]⟩,
      ⟨"input_uint256_view", InputUInt256.arguments (word "input_owner") (word "envelope_end")
        (word "read_priority_start") (word "read_priority_length") (word "gas_clock_next"),
        #[word "priority_clock_next"] ++ (Word256.ofPrefix "priority_cap").toArray⟩,
      ⟨"input_uint256_view", InputUInt256.arguments (word "input_owner") (word "envelope_end")
        (word "read_fee_start") (word "read_fee_length") (word "priority_clock_next"),
        #[word "fee_clock_next"] ++ (Word256.ofPrefix "fee_cap").toArray⟩,
      ⟨"input_uint256_view", InputUInt256.arguments (word "input_owner") (word "envelope_end")
        (word "read_value_start") (word "read_value_length") (word "fee_clock_next"),
        #[word "value_clock_next"] ++ decodedValue.toArray⟩,
      ⟨"input_uint256_view", InputUInt256.arguments (word "input_owner") (word "envelope_end")
        (word "read_chain_start") (word "read_chain_length") (word "value_clock_next"),
        #[word "clock"] ++ decodedChain.toArray⟩,
      ⟨"transaction_header_counted_data", headerArguments ++
        #[word "run", word "count_ticket", word "input_owner", word "source_start", word "total_length"],
        checkedResults⟩] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.Type2FeeValue
