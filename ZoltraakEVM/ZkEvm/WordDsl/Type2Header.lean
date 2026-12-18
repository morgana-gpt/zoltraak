import ZkEvm.WordDsl.RlpHeader

/-! A bounded EIP-1559 envelope/header-view sequence over actual input bytes.

The type byte, canonical outer header and exactly twelve ordered field headers
are bound by actual readonly histories and explicit RLP helper receipts. This
source returns byte views, not prover-asserted decoded integer values. Access
list children, signing rules, signature recovery and stateful admission remain
separate obligations. Header-level list containment is not child validation.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2Header
open StackStep

/-- The EIP-1559 signed payload order, without synonyms for existing fields. -/
def fieldNames : Array String :=
  #["chain", "nonce", "priority", "fee", "gas", "destination", "value", "data",
    "access", "parity", "r", "s"]

def arguments (owner envelopeEnd baseClock : Expr) : Array Expr :=
  #[owner, envelopeEnd, baseClock]

def field (index : Nat) : RlpHeader.Result :=
  RlpHeader.Result.ofPrefix fieldNames[index]!

/-- Return order: next clock, twelve (payload start, full length) pairs in
fieldNames order, then is_creation. Data occupies zero-based slots 15/16.
The caller already binds owner/envelope length through the logical arguments.
-/
def returns : Array Expr :=
  #[word "next_clock"] ++
    (fieldNames.flatMap fun registerPrefix =>
      let result := RlpHeader.Result.ofPrefix registerPrefix
      #[result.payloadStart, result.payloadLength]) ++ #[word "is_creation"]

private def integerWidths : Array (String × Nat) :=
  #[("chain", 32), ("nonce", 8), ("priority", 32), ("fee", 32), ("gas", 8),
    ("value", 32), ("parity", 1), ("r", 32), ("s", 32)]

def sequence : Source := Id.run do
  let outer := RlpHeader.Result.ofPrefix "outer"
  let mut inputs := #[
    named "input_owner" "Globally fresh admitted namespace-2 owner of the complete signed envelope",
    named "envelope_end" "Exact original signed-envelope byte length",
    named "base_clock" "Actual timestamp for the type-byte read, before every item-header read"] ++
    limbInputs "type_word" "Actual first physical immutable-input cell" ++
    #[named "type_time" "Previous timestamp of the first physical input cell"] ++
    RlpHeader.resultInputs "outer" "Actual outer signed-payload list header"
  let mut instructions := #[
    instruction "type_byte" "Actual envelope selector byte at original offset zero"
      (.slice (word "type_word_3") 56 8),
    instruction "type_time_difference" "Type-byte input history strictly precedes its actual read"
      (.sub64 (word "type_time") (word "base_clock") (some true)),
    instruction "type_length_difference" "A typed envelope contains bytes after its type selector"
      (.sub64 (literal 1) (word "envelope_end") (some true))]
  for offset in [1:15] do
    instructions := instructions.push (instruction
      (if offset = 14 then "next_clock" else s!"header_clock_{offset}")
      (if offset = 14 then "First timestamp available after the type and thirteen header reads"
       else s!"Actual item-header timestamp, {offset} reads after the type selector")
      (.add64 (word "base_clock") (literal offset) (some false)))
  let mut assertions := #[
    Assertion.equal (word "type_byte") (literal 2),
    .equal outer.isList (literal 1),
    .equal outer.itemEnd (word "envelope_end")]
  let mut calls := #[RlpHeader.call (word "input_owner") (word "envelope_end")
    (literal 1) (word "envelope_end") (word "header_clock_1") outer]
  let mut itemStart := outer.payloadStart
  for index in [:fieldNames.size] do
    let registerPrefix := fieldNames[index]!
    let result := field index
    inputs := inputs ++ RlpHeader.resultInputs registerPrefix
      s!"Field {index} ({registerPrefix}) in the actual EIP-1559 signed payload"
    calls := calls.push (RlpHeader.call (word "input_owner") (word "envelope_end")
      itemStart outer.itemEnd (word s!"header_clock_{index + 2}") result)
    assertions := assertions.push (.equal result.isList (literal (if index = 8 then 1 else 0)))
    itemStart := result.itemEnd
  assertions := assertions.push (.equal itemStart outer.itemEnd)
  for (registerPrefix, maximumBytes) in integerWidths do
    let result := RlpHeader.Result.ofPrefix registerPrefix
    instructions := instructions ++ #[
      instruction s!"{registerPrefix}_width_difference"
        s!"The complete canonical {registerPrefix} integer occupies at most {maximumBytes} bytes"
        (.sub64 (literal maximumBytes) result.payloadLength (some false)),
      instruction s!"{registerPrefix}_first_is_zero"
        s!"Canonical flag for a zero first payload byte of {registerPrefix}"
        (.isZero64 result.firstPayloadByte)]
    -- An unsigned zero is the empty byte string. Every nonempty integer has
    -- a nonzero leading byte; this also rejects singleton byte 0x00.
    assertions := assertions.push (.fieldMul (word s!"{registerPrefix}_first_is_zero")
      result.payloadLength (literal 0))
  for signatureName in #["r", "s"] do
    instructions := instructions.push (instruction s!"{signatureName}_nonempty_difference"
      s!"Signature integer {signatureName} is nonempty; scalar-order checks remain separate"
      (.sub64 (literal 0) (RlpHeader.Result.ofPrefix signatureName).payloadLength (some true)))
  let destination := RlpHeader.Result.ofPrefix "destination"
  let parity := RlpHeader.Result.ofPrefix "parity"
  instructions := instructions.push (instruction "is_creation"
    "Creation exactly when the authenticated destination byte string is empty"
    (.isZero64 destination.payloadLength))
  assertions := assertions ++ #[
    .fieldMul destination.payloadLength (destination.payloadLength.xor (literal 20)) (literal 0),
    .range parity.payloadLength 1,
    .equal parity.payloadLength parity.firstPayloadByte]
  let mut outputs := #[⟨"next_clock", "First clock after the type byte and thirteen item reads", word "next_clock"⟩]
  for registerPrefix in fieldNames do
    let result := RlpHeader.Result.ofPrefix registerPrefix
    outputs := outputs ++ #[
      ⟨s!"{registerPrefix}_start", s!"Exact original {registerPrefix} payload byte offset", result.payloadStart⟩,
      ⟨s!"{registerPrefix}_length", s!"Complete original {registerPrefix} payload byte length", result.payloadLength⟩]
  outputs := outputs.push ⟨"is_creation", "Empty destination flag from the actual byte view", word "is_creation"⟩
  return {
    name := "type2_header_sequence"
    inputs, instructions, assertions, outputs, calls
    receives := #[memory 2 (word "input_owner") (literal 0) (word "type_time") (Word256.ofPrefix "type_word")]
    sends := #[memory 2 (word "input_owner") (literal 0) (word "base_clock") (Word256.ofPrefix "type_word")]
    callable := some ⟨"type2_header_sequence", arguments (word "input_owner")
      (word "envelope_end") (word "base_clock")⟩
    returns }

def components : Array Source := #[sequence]

end ZkEvm.WordDsl.Type2Header
