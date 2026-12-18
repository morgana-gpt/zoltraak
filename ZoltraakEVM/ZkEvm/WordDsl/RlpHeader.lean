import ZkEvm.WordDsl.WordWindow

/-! Canonical RLP item-header reading from admitted immutable input words.

An item header identifies one byte string or one list payload. It does not
validate the contents of a list or interpret a byte string as an integer.
The explicit callable binds the byte owner, complete envelope length,
item start, containing payload end and actual readonly-history timestamp.
No host decoder, trusted validity flag or implicit sentinel is used.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.RlpHeader
open StackStep

inductive Shape where
  | singleton | short | long
  deriving DecidableEq

def Shape.label : Shape → String
  | .singleton => "singleton"
  | .short => "short"
  | .long => "long"

/-- The logical arguments deliberately exclude physical cell data/timestamps. -/
def arguments (owner envelopeEnd itemStart containerEnd clock : Expr) : Array Expr :=
  #[owner, envelopeEnd, itemStart, containerEnd, clock]

structure Result where
  payloadStart : Expr
  payloadLength : Expr
  itemEnd : Expr
  isList : Expr
  firstPayloadByte : Expr

def Result.toArray (result : Result) : Array Expr :=
  #[result.payloadStart, result.payloadLength, result.itemEnd,
    result.isList, result.firstPayloadByte]

def Result.ofPrefix (registerPrefix : String) : Result :=
  ⟨word s!"{registerPrefix}_payload_start", word s!"{registerPrefix}_payload_length",
    word s!"{registerPrefix}_item_end", word s!"{registerPrefix}_is_list",
    word s!"{registerPrefix}_first_payload_byte"⟩

def resultInputs (registerPrefix role : String) : Array NamedWord :=
  #[named s!"{registerPrefix}_payload_start" s!"{role}: first payload byte offset",
    named s!"{registerPrefix}_payload_length" s!"{role}: full payload byte length",
    named s!"{registerPrefix}_item_end" s!"{role}: exclusive encoded item end",
    named s!"{registerPrefix}_is_list" s!"{role}: list kind, otherwise byte string",
    named s!"{registerPrefix}_first_payload_byte" s!"{role}: first payload byte, zero for empty payload"]

def call (owner envelopeEnd itemStart containerEnd clock : Expr) (result : Result) : Call :=
  ⟨"rlp_item_header", arguments owner envelopeEnd itemStart containerEnd clock, result.toArray⟩

private def inputs : Array NamedWord :=
  #[named "input_owner" "Globally fresh admitted namespace-2 byte-image owner",
    named "envelope_end" "Exact original byte-image length, not its padded physical length",
    named "item_start" "First encoded byte of this RLP item",
    named "container_end" "Exclusive end of the containing list payload or envelope",
    named "clock" "Actual timestamp of these readonly input accesses"] ++
  limbInputs "first_word" "Input cell containing the item prefix" ++
  limbInputs "second_word" "Following input cell; ignored outside the physical byte image" ++
  #[named "first_time" "Previous timestamp of the prefix input cell",
    named "second_time" "Previous timestamp of the next input cell, if active"]

private def maskedSecond : Word256 := Word256.ofPrefix "second_masked"

/-- The next cell is active exactly when it exists in the admitted image.
Every coordinate of the inactive interaction is zero, including payload/time.
Only the first ceil(envelope_end/32) physical input cells need declarations.
-/
private def secondHistory (timestamp : Expr) : Array Expr :=
  #[word "second_active", (word "second_active").scale 2,
    word "second_owner_masked", word "second_index_masked", timestamp] ++
    maskedSecond.toArray

def body (shape : Shape) (alignment : Fin 4) : Source := Id.run do
  let window := WordWindow.fragment "header_window"
    (Word256.ofPrefix "first_word") maskedSecond (word "byte_offset") alignment
  let mut instructions := #[
    instruction "item_start_difference" "The item prefix is strictly before its containing end"
      (.sub64 (word "item_start") (word "container_end") (some true)),
    instruction "container_difference" "The complete containing end is within the original envelope"
      (.sub64 (word "envelope_end") (word "container_end") (some false)),
    instruction "first_index" "Physical 32-byte input cell containing the item prefix"
      (.slice (word "item_start") 5 59),
    instruction "byte_offset" "Byte coordinate of the prefix inside the first input cell"
      (.slice (word "item_start") 0 5),
    instruction "envelope_last_byte" "Nonempty input length minus one, without underflow"
      (.sub64 (word "envelope_end") (literal 1) (some false)),
    instruction "physical_limit_floor" "Last physical input index, including a partial final word"
      (.slice (word "envelope_last_byte") 5 59),
    instruction "physical_limit" "Exact ceil(envelope_end/32), without rounding overflow"
      (.add64 (word "physical_limit_floor") (literal 1) (some false)),
    instruction "second_index" "Physical cell after the prefix input cell"
      (.add64 (word "first_index") (literal 1) (some false)),
    instruction "second_active" "Use the next input history exactly when that physical cell exists"
      (.lessThan #[word "second_index"] #[word "physical_limit"]),
    instruction "second_owner_masked" "Zero the next owner when that cell does not exist"
      (.fieldMul (word "second_active") (word "input_owner")),
    instruction "second_index_masked" "Zero the next key when that cell does not exist"
      (.fieldMul (word "second_active") (word "second_index")),
    instruction "second_time_masked" "Zero the inactive previous timestamp"
      (.fieldMul (word "second_active") (word "second_time")),
    instruction "second_clock_masked" "Zero the inactive new timestamp"
      (.fieldMul (word "second_active") (word "clock")),
    instruction "first_time_difference" "The prefix cell's actual previous timestamp is strictly earlier"
      (.sub64 (word "first_time") (word "clock") (some true)),
    instruction "second_time_difference" "The active next cell's actual previous timestamp is strictly earlier"
      (.sub64 (word "second_time_masked") (word "clock") (some true))]
  for limb in [:4] do
    instructions := instructions.push (instruction s!"second_masked_{limb}"
      s!"Next input payload limb {limb}, zero when its history is inactive"
      (.fieldMul (word "second_active") (word s!"second_word_{limb}")))
  instructions := instructions ++ window.instructions ++ #[
    instruction "prefix" "Actual first encoded byte in network byte order"
      (.slice window.result.limb3 56 8),
    instruction "prefix_high" "Prefix bit selecting a prefixed item instead of a singleton"
      (.slice (word "prefix") 7 1)]
  let mut assertions := window.assertions
  let mut payloadStart := word "item_start"
  let mut payloadLength := literal 1
  let mut isList := literal 0
  let mut firstPayloadByte := word "prefix"
  if shape = .singleton then
    assertions := assertions.push (.equal (word "prefix_high") (literal 0))
  else
    assertions := assertions.push (.equal (word "prefix_high") (literal 1))
    instructions := instructions ++ #[
      instruction "item_is_list" "Prefix kind bit: one for list, zero for byte string"
        (.slice (word "prefix") 6 1),
      instruction "prefix_length_bits" "Low six prefix bits selecting the canonical length form"
        (.slice (word "prefix") 0 6)]
    isList := word "item_is_list"
    if shape = .short then
      instructions := instructions ++ #[
        instruction "short_length_difference" "Short-form payload has length at most 55"
          (.sub64 (literal 55) (word "prefix_length_bits") (some false)),
        instruction "payload_start" "Short header has exactly one byte; overflow forbidden"
          (.add64 (word "item_start") (literal 1) (some false)),
        instruction "short_first_byte" "Actual byte immediately after the short header"
          (.slice window.result.limb3 48 8),
        instruction "short_first_high" "First payload byte is at least 128 exactly when this bit is one"
          (.slice (word "short_first_byte") 7 1),
        instruction "short_is_one" "Canonical flag for a one-byte short payload"
          (.isZero64 ((word "prefix_length_bits").xor (literal 1))),
        instruction "short_one_string" "Only a one-byte string, not a list, has the singleton canonicality rule"
          (.fieldMul (word "short_is_one") ((word "item_is_list").xor (literal 1))),
        instruction "short_is_empty" "Canonical flag for an empty short payload"
          (.isZero64 (word "prefix_length_bits")),
        instruction "short_first_masked" "Return zero instead of reading a semantic byte for an empty payload"
          (.fieldMul (word "short_first_byte") ((word "short_is_empty").xor (literal 1)))]
      assertions := assertions.push (.fieldMul (word "short_one_string")
        ((word "short_first_high").xor (literal 1)) (literal 0))
      payloadStart := word "payload_start"
      payloadLength := word "prefix_length_bits"
      firstPayloadByte := word "short_first_masked"
    else
      instructions := instructions ++ #[
        instruction "length_of_length" "Number of big-endian length bytes in the long header"
          (.sub64 (word "prefix_length_bits") (literal 55) (some false)),
        instruction "length_of_length_positive" "A long header contains at least one length byte"
          (.sub64 (literal 0) (word "length_of_length") (some true)),
        instruction "unused_length_bytes" "At most eight length bytes; full 64-bit lengths are retained"
          (.sub64 (literal 8) (word "length_of_length") (some false)),
        instruction "length_first_seven" "First seven candidate length bytes, excluding the prefix"
          (.slice window.result.limb3 0 56),
        instruction "length_eighth" "Eighth candidate length byte"
          (.slice window.result.limb2 56 8),
        Instruction.shift64
          (named "payload_length" "Complete big-endian payload length, without a low-bit projection")
          (named "length_shift_mask" "Mask for the bounded long-length shift")
          (named "length_shift_retained" "Retained length bytes in the bounded shift")
          (((word "length_first_seven").scale 256).xor (word "length_eighth"))
          ((word "unused_length_bytes").scale 8) .right,
        instruction "length_first_byte" "Actual first byte of the encoded length"
          (.slice window.result.limb3 48 8),
        instruction "length_has_leading_zero" "A long header must not start its length with zero"
          (.isZero64 (word "length_first_byte")),
        instruction "long_length_difference" "Long form requires payload length at least 56"
          (.sub64 (word "payload_length") (literal 56) (some false)),
        instruction "header_length" "Prefix plus complete length-of-length"
          (.add64 (word "length_of_length") (literal 1) (some false)),
        instruction "payload_start" "Complete long-header end; overflow forbidden"
          (.add64 (word "item_start") (word "header_length") (some false)),
        instruction "long_first_payload_byte" "Actual first payload byte after the canonical long header"
          (.codeByte window.result.toArray ((word "header_length").xor (literal 31)))]
      assertions := assertions.push (.equal (word "length_has_leading_zero") (literal 0))
      payloadStart := word "payload_start"
      payloadLength := word "payload_length"
      firstPayloadByte := word "long_first_payload_byte"
  instructions := instructions ++ #[
    instruction "item_end" "Complete payload end; 64-bit addition must not overflow"
      (.add64 payloadStart payloadLength (some false)),
    instruction "item_end_difference" "The full encoded item fits inside its containing payload"
      (.sub64 (word "container_end") (word "item_end") (some false))]
  let result : Result := ⟨payloadStart, payloadLength, word "item_end", isList, firstPayloadByte⟩
  return {
    name := s!"rlp_item_header_{shape.label}_alignment_{alignment.val}"
    inputs, instructions, assertions
    outputs := #[
      ⟨"payload_start", "First semantic payload byte offset", payloadStart⟩,
      ⟨"payload_length", "Full payload length in bytes", payloadLength⟩,
      ⟨"item_end", "Exclusive encoded item end", word "item_end"⟩,
      ⟨"is_list", "Canonical list-kind flag", isList⟩,
      ⟨"first_payload_byte", "First payload byte, zero for an empty payload", firstPayloadByte⟩]
    receives := #[
      memory 2 (word "input_owner") (word "first_index") (word "first_time") (Word256.ofPrefix "first_word"),
      secondHistory (word "second_time_masked")]
    sends := #[
      memory 2 (word "input_owner") (word "first_index") (word "clock") (Word256.ofPrefix "first_word"),
      secondHistory (word "second_clock_masked")]
    callable := some ⟨"rlp_item_header", arguments (word "input_owner") (word "envelope_end")
      (word "item_start") (word "container_end") (word "clock")⟩
    calls := #[], returns := result.toArray }

def components : Array Source := Id.run do
  let mut result := #[]
  for shape in #[Shape.singleton, .short, .long] do
    for alignment in List.finRange 4 do
      result := result.push (body shape alignment)
  return result

end ZkEvm.WordDsl.RlpHeader
