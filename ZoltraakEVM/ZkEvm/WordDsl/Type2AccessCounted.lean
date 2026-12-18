import ZkEvm.WordDsl.Type2FeeValue
import ZkEvm.WordDsl.Type2AccessList

/-! Bind actual access-list occurrence counts into the checked fee caller.

The earlier 17-word result contract is unchanged. Both access-count values
are private receipt results from parsing the actual RLP payload, rather than
independent logical inputs. This does not populate the EVM initial warm set.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2AccessCounted
open StackStep

def scalarInputs : Array NamedWord := Type2FeeValue.scalarInputs.filter (fun input =>
  input.name != "access_addresses" && input.name != "access_storage_keys")

def arguments : Array Expr := scalarInputs.map (fun input => word input.name) ++
  (Word256.ofPrefix "expected_chain_id").toArray ++
  #[word "run", word "count_ticket", word "input_owner", word "envelope_end", word "base_clock"]

def source : Source := Id.run do
  let previous := Type2FeeValue.source
  let chain := Word256.ofPrefix "decoded_chain"
  let retainedInputs := previous.inputs.filter (fun input =>
    input.name != "access_addresses" && input.name != "access_storage_keys") |>.map (fun input =>
      if input.name = "clock" then
        named "chain_clock_next" "Actual next clock after decoding the complete chain identifier"
      else input)
  let parsedScalars := previous.calls.extract 0 6
  let bridge := previous.calls.back?
  return { previous with
    name := "helper_type2_access_counted_data"
    inputs := retainedInputs ++ #[
      named "clock" "Actual next clock after the complete access-list traversal; owns the data-count request",
      named "access_addresses" "Bound actual number of address occurrences, including duplicates",
      named "access_storage_keys" "Bound actual number of storage-key occurrences, including duplicates"]
    instructions := #[instruction "access_end" "Exact actual RLP access payload end; overflow is forbidden"
      (.add64 (word "read_access_start") (word "read_access_length") (some false))]
    callable := some ⟨"type2_access_counted_data", arguments⟩
    calls := parsedScalars ++ #[
      ⟨"input_uint256_view", InputUInt256.arguments (word "input_owner") (word "envelope_end")
        (word "read_chain_start") (word "read_chain_length") (word "value_clock_next"),
        #[word "chain_clock_next"] ++ chain.toArray⟩,
      ⟨"type2_access_list", Type2AccessList.arguments (word "input_owner") (word "envelope_end")
        (word "read_access_start") (word "access_end") (word "chain_clock_next"),
        #[word "clock", word "access_addresses", word "access_storage_keys"]⟩] ++
        bridge.toArray }

def components : Array Source := #[source]

end ZkEvm.WordDsl.Type2AccessCounted
