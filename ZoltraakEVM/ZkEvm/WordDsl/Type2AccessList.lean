import ZkEvm.WordDsl.RlpHeader

/-! Count actual type-2 access-list occurrences through recursive receipts.

Every entry is exactly [address, keys], with a 20-byte string address and a
list of 32-byte string keys. These are byte strings, so leading zeros and
all-zero payloads are valid. Duplicate entries and keys are counted again.
This parser does not emit account/slot warmth or authenticate state.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2AccessList
open StackStep

def arguments (owner envelopeEnd cursor containerEnd clock : Expr) : Array Expr :=
  #[owner, envelopeEnd, cursor, containerEnd, clock]

private def inputs : Array NamedWord := #[
  named "input_owner" "Admitted immutable-input owner of the original signed envelope",
  named "envelope_end" "Exact original signed-envelope byte length",
  named "cursor" "First unconsumed encoded child in this payload",
  named "container_end" "Exact exclusive end of this payload",
  named "clock" "Actual next available readonly-history clock"]

private def args : Array Expr := arguments (word "input_owner") (word "envelope_end")
  (word "cursor") (word "container_end") (word "clock")

private def contained : Instruction :=
  instruction "container_margin" "Even an empty payload ends inside the original byte image"
    (.sub64 (word "envelope_end") (word "container_end") (some false))

private def nextClock : Instruction :=
  instruction "clock_next" "The empty continuation strictly advances the clock; overflow is forbidden"
    (.add64 (word "clock") (literal 1) (some false))

def keysEmpty : Source := {
  name := "type2_access_keys_empty"
  inputs
  instructions := #[contained, nextClock]
  assertions := #[.equal (word "cursor") (word "container_end")]
  outputs := #[⟨"next_clock", "First clock after this empty key-list suffix", word "clock_next"⟩,
    ⟨"key_count", "No key occurs in the empty suffix", literal 0⟩]
  receives := #[], sends := #[], calls := #[]
  callable := some ⟨"type2_access_keys", args⟩
  returns := #[word "clock_next", literal 0] }

def keysMore : Source := Id.run do
  let key := RlpHeader.Result.ofPrefix "key"
  return {
    name := "type2_access_keys_more"
    inputs := inputs ++ RlpHeader.resultInputs "key" "Actual next storage-key item" ++ #[
      named "tail_clock_next" "Bound recursive key-suffix clock",
      named "tail_key_count" "Bound recursive count of the remaining key occurrences"]
    instructions := #[contained,
      instruction "item_progress" "The actual encoded key advances strictly inside the payload"
        (.sub64 (word "cursor") key.itemEnd (some true)),
      instruction "clock_after_header" "One actual RLP header read, with checked clock increment"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "tail_clock_progress" "The recursive suffix strictly advances its actual clock"
        (.sub64 (word "clock_after_header") (word "tail_clock_next") (some true)),
      instruction "key_count" "Count this occurrence, including a duplicate; overflow is forbidden"
        (.add64 (word "tail_key_count") (literal 1) (some false))]
    assertions := #[.equal key.isList (literal 0), .equal key.payloadLength (literal 32)]
    outputs := #[⟨"next_clock", "First clock after all actual key-item reads", word "tail_clock_next"⟩,
      ⟨"key_count", "Number of key occurrences, without deduplication", word "key_count"⟩]
    receives := #[], sends := #[]
    callable := some ⟨"type2_access_keys", args⟩
    returns := #[word "tail_clock_next", word "key_count"]
    calls := #[
      RlpHeader.call (word "input_owner") (word "envelope_end") (word "cursor")
        (word "container_end") (word "clock") key,
      ⟨"type2_access_keys", arguments (word "input_owner") (word "envelope_end") key.itemEnd
        (word "container_end") (word "clock_after_header"),
        #[word "tail_clock_next", word "tail_key_count"]⟩] }

def entry : Source := Id.run do
  let item := RlpHeader.Result.ofPrefix "entry"
  let address := RlpHeader.Result.ofPrefix "address"
  let keys := RlpHeader.Result.ofPrefix "keys"
  return {
    name := "type2_access_entry"
    inputs := inputs ++ RlpHeader.resultInputs "entry" "Actual access-list entry" ++
      RlpHeader.resultInputs "address" "Actual first entry child, a fixed-width byte address" ++
      RlpHeader.resultInputs "keys" "Actual second entry child, the storage-key list" ++ #[
      named "keys_clock_next" "Bound clock after traversing the entire actual key list",
      named "key_count" "Bound count of every actual key occurrence in this entry"]
    instructions := #[contained,
      instruction "entry_progress" "The actual encoded entry advances strictly"
        (.sub64 (word "cursor") item.itemEnd (some true)),
      instruction "address_clock" "Address header follows the actual entry header"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "keys_clock" "Key-list header follows the actual address header"
        (.add64 (word "address_clock") (literal 1) (some false)),
      instruction "keys_payload_clock" "Key-item traversal starts after all three actual headers"
        (.add64 (word "keys_clock") (literal 1) (some false)),
      instruction "keys_clock_progress" "Even an empty key list strictly advances the continuation clock"
        (.sub64 (word "keys_payload_clock") (word "keys_clock_next") (some true))]
    assertions := #[.equal item.isList (literal 1),
      .equal address.isList (literal 0), .equal address.payloadLength (literal 20),
      .equal keys.isList (literal 1),
      .equal keys.itemEnd item.itemEnd]
    outputs := #[⟨"entry_end", "Exclusive end of this exact two-child encoded entry", item.itemEnd⟩,
      ⟨"next_clock", "First clock after all actual headers and key occurrences", word "keys_clock_next"⟩,
      ⟨"key_count", "Number of actual key occurrences in this entry", word "key_count"⟩]
    receives := #[], sends := #[]
    callable := some ⟨"type2_access_entry", args⟩
    returns := #[item.itemEnd, word "keys_clock_next", word "key_count"]
    calls := #[
      RlpHeader.call (word "input_owner") (word "envelope_end") (word "cursor")
        (word "container_end") (word "clock") item,
      RlpHeader.call (word "input_owner") (word "envelope_end") item.payloadStart
        item.itemEnd (word "address_clock") address,
      RlpHeader.call (word "input_owner") (word "envelope_end") address.itemEnd
        item.itemEnd (word "keys_clock") keys,
      ⟨"type2_access_keys", arguments (word "input_owner") (word "envelope_end") keys.payloadStart
        keys.itemEnd (word "keys_payload_clock"), #[word "keys_clock_next", word "key_count"]⟩] }

def listEmpty : Source := {
  name := "type2_access_list_empty"
  inputs
  instructions := #[contained, nextClock]
  assertions := #[.equal (word "cursor") (word "container_end")]
  outputs := #[⟨"next_clock", "First clock after the empty access-list suffix", word "clock_next"⟩,
    ⟨"address_count", "No entry occurs in the empty suffix", literal 0⟩,
    ⟨"key_count", "No key occurs in the empty suffix", literal 0⟩]
  receives := #[], sends := #[], calls := #[]
  callable := some ⟨"type2_access_list", args⟩
  returns := #[word "clock_next", literal 0, literal 0] }

def listMore : Source := {
  name := "type2_access_list_more"
  inputs := inputs ++ #[
    named "entry_end" "Bound actual encoded end of the next exact two-child entry",
    named "entry_clock_next" "Bound next clock after the actual entry and all of its keys",
    named "entry_key_count" "Bound occurrence count for this entry's actual keys",
    named "tail_clock_next" "Bound actual next clock after the remaining entries",
    named "tail_address_count" "Bound number of remaining entry occurrences",
    named "tail_key_count" "Bound number of remaining key occurrences"]
  instructions := #[contained,
    instruction "entry_progress" "Recursive traversal strictly advances the encoded cursor"
      (.sub64 (word "cursor") (word "entry_end") (some true)),
    instruction "entry_end_margin" "The next entry is contained in the exact access-list payload"
      (.sub64 (word "container_end") (word "entry_end") (some false)),
    instruction "entry_clock_progress" "The actual entry strictly advances its readonly clock"
      (.sub64 (word "clock") (word "entry_clock_next") (some true)),
    instruction "tail_clock_progress" "The remaining suffix strictly advances its readonly clock"
      (.sub64 (word "entry_clock_next") (word "tail_clock_next") (some true)),
    instruction "address_count" "Count this address occurrence, including duplicates; no overflow"
      (.add64 (word "tail_address_count") (literal 1) (some false)),
    instruction "key_count" "Count every key occurrence across entries; no overflow"
      (.add64 (word "entry_key_count") (word "tail_key_count") (some false))]
  assertions := #[]
  outputs := #[⟨"next_clock", "First clock after the complete actual payload", word "tail_clock_next"⟩,
    ⟨"address_count", "Number of address occurrences, without deduplication", word "address_count"⟩,
    ⟨"key_count", "Number of storage-key occurrences, without deduplication", word "key_count"⟩]
  receives := #[], sends := #[]
  callable := some ⟨"type2_access_list", args⟩
  returns := #[word "tail_clock_next", word "address_count", word "key_count"]
  calls := #[
    ⟨"type2_access_entry", args, #[word "entry_end", word "entry_clock_next", word "entry_key_count"]⟩,
    ⟨"type2_access_list", arguments (word "input_owner") (word "envelope_end") (word "entry_end")
      (word "container_end") (word "entry_clock_next"),
      #[word "tail_clock_next", word "tail_address_count", word "tail_key_count"]⟩] }

def components : Array Source := #[keysEmpty, keysMore, entry, listEmpty, listMore]

end ZkEvm.WordDsl.Type2AccessList
