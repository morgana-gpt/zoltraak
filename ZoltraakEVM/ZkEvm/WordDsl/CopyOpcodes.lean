import ZkEvm.WordDsl.CopyProtocol
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.OpcodeDefined

/-! Direct successful byte-copy opcode clients. Gas is paid before a job
starts. The byte cursor and saved execution control use CopyProtocol's
explicit ABI; the opcode does not issue independent read/write services.
The rare quote/fault clients are defined separately from these fast paths.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CopyOpcodes
open StackStep CopyProtocol

inductive Kind where
  | memory | code | calldata | returndata
  deriving DecidableEq

private def Kind.opcode : Kind → Nat
  | .memory => 0x5e | .code => 0x39 | .calldata => 0x37 | .returndata => 0x3e

private def Kind.label : Kind → String
  | .memory => "MCOPY_0x5E" | .code => "CODECOPY_0x39"
  | .calldata => "CALLDATACOPY_0x37" | .returndata => "RETURNDATACOPY_0x3E"

private def descriptor : Word256 := ⟨word "slice_owner", word "slice_base", word "slice_length", word "slice_space"⟩

private def descriptorInputs : Array NamedWord := #[
  named "slice_owner" "Immutable source resource owner", named "slice_base" "Immutable slice byte base",
  named "slice_length" "Immutable slice byte length", named "slice_space" "Immutable source namespace, RAM 0 or admitted input 2",
  named "descriptor_time" "Previous frame-descriptor timestamp"]

private def descriptorGuards : Array Instruction × Array Assertion :=
  (#[instruction "descriptor_end" "Descriptor byte base plus length cannot overflow"
      (.add64 (word "slice_base") (word "slice_length") (some false)),
     instruction "descriptor_owner_overlap" "Exact OR of namespace and source-owner difference"
      (.and64 (word "slice_space") ((word "slice_owner").xor (word "frame"))),
     instruction "descriptor_aliases_frame" "Canonical descriptor/current-RAM alias flag"
      (.isZero64 ((((word "slice_space").xor (word "slice_owner")).xor (word "frame")).xor
        (word "descriptor_owner_overlap")))],
   #[.fieldMul (word "slice_space") ((word "slice_space").xor (literal 2)) (literal 0),
     .fieldMul (word "slice_length") (word "descriptor_aliases_frame") (literal 0)])

private def sliceData (kind : Kind) : Expr × Expr × Expr × Expr :=
  if kind == .memory then (literal 0, word "frame", literal 0, literal 0)
  else if kind == .code then (literal 5, word "code", literal 0, word "code_size")
  else (word "slice_space", word "slice_owner", word "slice_base", word "slice_length")

private def priceInstructions (length : Expr) : Array Instruction := #[
  instruction "rounded_length" "Round the complete checked byte count up for word pricing"
    (.add64 length (literal 31) (some false)),
  instruction "copy_words" "Complete rounded word count; may require 22 bits" (.slice (word "rounded_length") 5 59),
  instruction "copy_tripled" "Three gas per rounded word" (.add64 (word "copy_words") ((word "copy_words").scale 2) (some false)),
  instruction "copy_price" "Base three gas plus the complete word charge" (.add64 (word "copy_tripled") (literal 3) (some false))]

private def bounds (value : Word256) : Array Assertion :=
  #[.range value.limb0 26, .equal value.limb1 (literal 0), .equal value.limb2 (literal 0), .equal value.limb3 (literal 0)]

private def successful (kind : Kind) (grows : Bool) : Source := Id.run do
  let ram := kind == .memory
  let strict := kind == .returndata
  let hasDescriptor := kind == .calldata || strict
  let destination := Word256.ofPrefix "destination"
  let source := Word256.ofPrefix "source"
  let length := Word256.ofPrefix "length"
  let inputs := executionInputs ++ limbInputs "code_word" "Padded successor code block" ++
    limbInputs "destination" "Target EVM byte offset" ++ limbInputs "source" "Source EVM byte offset" ++
    limbInputs "length" "Copied EVM byte count" ++
    #[named "destination_time" "Previous destination-operand timestamp", named "source_time" "Previous source-operand timestamp",
      named "length_time" "Previous length-operand timestamp", named "code_time" "Previous successor-code timestamp"] ++
    (if hasDescriptor then descriptorInputs else #[]) ++
    (if grows then #[named "expanded_gas" "Explicit successful memory charging result"] else #[])
  let packedPrice := (word "copy_price").xor (literal (3 * 2 ^ 32))
  let mut instructions := priceInstructions length.limb0 ++ #[
    instruction "positive_length" "Successful nonempty-copy conformation" (.sub64 length.limb0 (literal 1) (some false)),
    instruction "clock_next" "First copy-engine timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Successor PC after its authenticated byte fetch" (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_charged" "Immediate complete copy price and three consumed stack cells" (.sub64 (word "hot") packedPrice (some false)),
    instruction "gas_after_price" "Remaining gas before memory expansion" (.slice (word "hot_charged") 0 32),
    instruction "height_next" "Stack height after the three copy operands" (.slice (word "hot_charged") 32 11),
    instruction "top_index" "Original top stack index; bounds the incoming height" (.add64 (word "height_next") (literal 2) (some false)),
    instruction "source_index" "Original source-operand stack index" (.add64 (word "height_next") (literal 1) (some false)),
    instruction "old_extent" "Previously paid memory extent" (.slice (word "hot") 43 21)]
  let mut assertions := bounds destination ++ bounds length ++ #[.range (word "top_index") 10]
  let (space, owner, base, size) := sliceData kind
  let mut maximum := destination.limb0
  if ram then
    assertions := assertions ++ bounds source
    instructions := instructions ++ #[
      instruction "source_above_destination" "Canonical unsigned maximum selector" (.lessThan #[destination.limb0] #[source.limb0]),
      instruction "maximum_change" "Select the larger RAM endpoint base" (.fieldMul (word "source_above_destination") (destination.limb0.xor source.limb0))]
    maximum := destination.limb0.xor (word "maximum_change")
  instructions := instructions ++ #[
    instruction "range_end" "Complete largest byte endpoint" (.add64 maximum length.limb0 (some false)),
    instruction "rounded_end" "Rounded memory endpoint" (.add64 (word "range_end") (literal 31) (some false)),
    instruction "required_extent" "Complete memory requirement before any bound check" (.slice (word "rounded_end") 5 59)]
  if grows then
    instructions := instructions.push (instruction "growth_difference" "The charged extent strictly increases" (.sub64 (word "old_extent") (word "required_extent") (some true)))
    assertions := assertions ++ #[.range (word "required_extent") 21, .range (word "expanded_gas") 32]
  else instructions := instructions.push (instruction "within_difference" "All RAM bytes are already paid" (.sub64 (word "old_extent") (word "required_extent") (some false)))
  if hasDescriptor then
    let (checks, guards) := descriptorGuards
    instructions := instructions ++ checks ++ #[instruction "descriptor_difference" "Strict frame descriptor timestamp"
      (.sub64 (word "descriptor_time") (word "clock") (some true))]
    assertions := assertions ++ guards
  let mut sourceAddress := source.limb0
  let mut valid := length.limb0
  if strict then
    instructions := instructions ++ #[
      instruction "source_remaining" "Strict returndata offset must be within its slice" (.sub64 size source.limb0 (some false)),
      instruction "strict_tail_difference" "The complete copied range fits the returndata slice"
        (.sub64 (word "source_remaining") length.limb0 (some false)),
      instruction "source_address" "Returndata physical source address" (.add64 base source.limb0 (some false))]
    assertions := assertions ++ #[.equal source.limb1 (literal 0), .equal source.limb2 (literal 0), .equal source.limb3 (literal 0)]
    sourceAddress := word "source_address"
  else if !ram then
    instructions := instructions ++ #[
      instruction "source_inside" "Canonical full-width source index versus slice length" (.lessThan source.toArray #[size, literal 0, literal 0, literal 0]),
      instruction "source_remaining" "Modular remaining bytes, used only inside the slice" (.sub64 size source.limb0 none),
      instruction "short_source" "Canonical short-source-prefix selector" (.lessThan #[word "source_remaining"] #[length.limb0]),
      instruction "minimum_change" "Take the smaller remaining source length or requested length"
        (.fieldMul (word "short_source") ((word "source_remaining").xor length.limb0)),
      instruction "valid_source" "Valid bytes are zero for any out-of-range 256-bit source index"
        (.fieldMul (word "source_inside") (length.limb0.xor (word "minimum_change"))),
      instruction "source_candidate" "Modular candidate address, ignored outside the slice" (.add64 base source.limb0 none)]
    let sourceEnd := if hasDescriptor then word "descriptor_end" else size
    instructions := instructions.push (instruction "source_address_change" "Use the physical slice end when padding the entire source"
      (.fieldMul (word "source_inside") ((word "source_candidate").xor sourceEnd)))
    sourceAddress := sourceEnd.xor (word "source_address_change")
    valid := word "valid_source"
  let mut backward := literal 0
  if ram then
    instructions := instructions ++ #[
      instruction "ram_source_end" "Complete RAM source endpoint" (.add64 source.limb0 length.limb0 (some false)),
      instruction "destination_above_source" "First overlap-direction condition" (.lessThan #[source.limb0] #[destination.limb0]),
      instruction "destination_below_source_end" "Second overlap-direction condition" (.lessThan #[destination.limb0] #[word "ram_source_end"]),
      instruction "copy_backward" "Backward exactly for an overlapping higher destination"
        (.fieldMul (word "destination_above_source") (word "destination_below_source_end"))]
    backward := word "copy_backward"
  instructions := instructions ++ #[
    instruction "pc_low" "Successor byte coordinate in the padded code block" (.slice (word "pc") 0 5),
    instruction "fetched" "Authenticated successor opcode" (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "destination_difference" "Strict destination-operand timestamp" (.sub64 (word "destination_time") (word "clock") (some true)),
    instruction "source_difference" "Strict source-operand timestamp" (.sub64 (word "source_time") (word "clock") (some true)),
    instruction "length_difference" "Strict length-operand timestamp" (.sub64 (word "length_time") (word "clock") (some true)),
    instruction "code_difference" "Strict successor-code timestamp" (.sub64 (word "code_time") (word "clock") (some true))]
  let carries := ((word "hot").xor (packedPrice.xor (literal (2 ^ 64 - 1)))).xor (word "hot_charged")
  assertions := assertions.push (.and64 carries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43)))
  let gasNext := if grows then word "expanded_gas" else word "gas_after_price"
  let extentNext := if grows then word "required_extent" else word "old_extent"
  let hotNext := ((word "hot_charged").xor ((word "gas_after_price").xor gasNext)).xor
    (((word "old_extent").xor extentNext).scale (2 ^ 43))
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let mut receives := #[control (literal kind.opcode) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "top_index") (word "destination_time") destination,
    memory 3 (word "frame") (word "source_index") (word "source_time") source,
    memory 3 (word "frame") (word "height_next") (word "length_time") length,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[
    memory 3 (word "frame") (word "top_index") (word "clock") destination,
    memory 3 (word "frame") (word "source_index") (word "clock") source,
    memory 3 (word "frame") (word "height_next") (word "clock") length,
    memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word"),
    sliceCursor (word "run") (word "clock") (word "clock_next") space owner sourceAddress
      (word "frame") destination.limb0 length.limb0 valid backward,
    savedControl (word "run") (word "clock") (word "fetched") (word "frame") (word "code") (word "pc_next") hotNext (word "code_size")]
  if hasDescriptor then
    receives := receives.push (memory 4 (word "frame") (literal (if strict then 0x101 else 0x100)) (word "descriptor_time") descriptor)
    sends := sends.push (memory 4 (word "frame") (literal (if strict then 0x101 else 0x100)) (word "clock") descriptor)
  let maxWord : Word256 := ⟨maximum, literal 0, literal 0, literal 0⟩
  return {
    name := s!"opcode_{kind.label}_{if grows then "grow" else "within"}"
    inputs, instructions, assertions, receives, sends, outputs := #[]
    calls := if !grows then #[] else #[{
      callee := "memory_expand", arguments := #[word "gas_after_price", word "old_extent"] ++ maxWord.toArray ++ length.toArray,
      results := #[gasNext, extentNext] : Call }] }

private def empty (strict : Bool) : Except String Source := do
  let opcode := if strict then literal 0x3e else word "source_opcode"
  let lookup : Option OpcodeSet.Fragment ← if strict then pure none else do
    let group ← OpcodeSet.fragment "empty_opcode" opcode #[0x37,0x39,0x5e]
    pure (some group)
  let mut instructions := (lookup.map (·.instructions)).getD #[] ++ #[
    instruction "clock_next" "Next opcode timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "PC after the successor fetch" (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Immediate base gas and all three consumed operands"
      (.sub64 (word "hot") (literal (3 + 3 * 2 ^ 32)) (some false)),
    instruction "height_next" "Stack height after the empty copy" (.slice (word "hot_next") 32 11),
    instruction "top_index" "Original top index; enforces height at most 1024"
      (.add64 (word "height_next") (literal 2) (some false)),
    instruction "pc_low" "Successor byte offset in the padded code block" (.slice (word "pc") 0 5),
    instruction "fetched" "Authenticated successor opcode" (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "length_difference" "Strict zero-length stack-cell timestamp" (.sub64 (word "length_time") (word "clock") (some true)),
    instruction "code_difference" "Strict successor-code timestamp" (.sub64 (word "code_time") (word "clock") (some true))]
  let carries := ((word "hot").xor (literal (Nat.xor (2 ^ 64 - 1) (3 + 3 * 2 ^ 32)))).xor (word "hot_next")
  let mut assertions := (lookup.map (·.assertions)).getD #[] ++ #[
    .range (word "top_index") 10,
    .and64 carries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43))]
  if strict then
    let (checks, guards) := descriptorGuards
    instructions := instructions ++ checks ++ #[
      instruction "source_index" "Original source operand index" (.add64 (word "height_next") (literal 1) (some false)),
      instruction "strict_empty_difference" "Even a zero-length returndata offset cannot exceed the slice length"
        (.sub64 (word "slice_length") (word "source_0") (some false)),
      instruction "source_difference" "Strict source-operand timestamp" (.sub64 (word "source_time") (word "clock") (some true)),
      instruction "descriptor_difference" "Strict returndata descriptor timestamp" (.sub64 (word "descriptor_time") (word "clock") (some true))]
    assertions := assertions ++ guards ++ #[.equal (word "source_1") (literal 0),
      .equal (word "source_2") (literal 0), .equal (word "source_3") (literal 0)]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let mut receives := #[control opcode (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "height_next") (word "length_time") Word256.zero,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
    memory 3 (word "frame") (word "height_next") (word "clock") Word256.zero,
    memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")]
  if strict then
    receives := receives ++ #[memory 3 (word "frame") (word "source_index") (word "source_time") (Word256.ofPrefix "source"),
      memory 4 (word "frame") (literal 0x101) (word "descriptor_time") descriptor]
    sends := sends ++ #[memory 3 (word "frame") (word "source_index") (word "clock") (Word256.ofPrefix "source"),
      memory 4 (word "frame") (literal 0x101) (word "clock") descriptor]
  return {
    name := if strict then "opcode_RETURNDATACOPY_0x3E_empty"
      else "opcode_family_MCOPY_0x5E__CODECOPY_0x39__CALLDATACOPY_0x37_empty"
    inputs := executionInputs ++ limbInputs "code_word" "Padded successor code block" ++
      #[named "length_time" "Previous zero-length stack-cell timestamp", named "code_time" "Previous code timestamp"] ++
      (if strict then limbInputs "source" "Strict returndata source offset" ++ descriptorInputs ++
        #[named "source_time" "Previous source stack-cell timestamp"]
       else #[named "source_opcode" "Actual checked member of the shared empty-copy family"])
    instructions, assertions, receives, sends, outputs := #[] }

private def lengthNonzero : Array Instruction := #[
  instruction "length_overlap_01" "Conjunction for exact full-word byte-count OR" (.and64 (word "length_0") (word "length_1")),
  instruction "length_overlap_012" "Conjunction for exact third count limb"
    (.and64 (((word "length_0").xor (word "length_1")).xor (word "length_overlap_01")) (word "length_2")),
  instruction "length_overlap_0123" "Conjunction for exact final count limb"
    (.and64 (((((word "length_0").xor (word "length_1")).xor (word "length_overlap_01")).xor
      (word "length_2")).xor (word "length_overlap_012")) (word "length_3")),
  instruction "length_zero" "Canonical flag that the complete 256-bit byte count is zero"
    (.isZero64 (((((((word "length_0").xor (word "length_1")).xor (word "length_overlap_01")).xor
      (word "length_2")).xor (word "length_overlap_012")).xor (word "length_3")).xor (word "length_overlap_0123")))]

private def gatedTimestamp (registerPrefix : String) (active timestamp : Expr) : Array Instruction × Array Assertion × Expr :=
  (#[instruction s!"{registerPrefix}_earlier" "Canonical strict timestamp comparison"
      (.lessThan #[timestamp] #[word "clock"]),
     instruction s!"{registerPrefix}_time_change" "Advance this history exactly when active"
      (.fieldMul active (timestamp.xor (word "clock")))],
   #[.fieldMul active ((literal 1).xor (word s!"{registerPrefix}_earlier")) (literal 0)],
   timestamp.xor (word s!"{registerPrefix}_time_change"))

/-- One rare body per opcode handles real failures and completed execution
whose fetched successor is undefined. It never suppresses effects of a
successfully completed current opcode merely because its successor faults.
-/
private def pessimistic (kind : Kind) : Source := Id.run do
  let ram := kind == .memory
  let strict := kind == .returndata
  let hasDescriptor := kind == .calldata || strict
  let destination := Word256.ofPrefix "destination"
  let source := Word256.ofPrefix "source"
  let length := Word256.ofPrefix "length"
  let (space, owner, base, size) := sliceData kind
  let nonempty := (literal 1).xor (word "length_zero")
  let mut instructions := #[
    instruction "clock_positive" "Failed visits also begin at a positive opcode timestamp" (.sub64 (word "clock") (literal 1) (some false)),
    instruction "clock_next" "First engine timestamp or immediate failed-job completion" (.add64 (word "clock") (literal 1) (some false)),
    instruction "remaining_gas" "Incoming gas field" (.slice (word "hot") 0 32),
    instruction "height" "Incoming stack-height field" (.slice (word "hot") 32 11),
    instruction "old_extent" "Incoming paid-memory field" (.slice (word "hot") 43 21),
    instruction "length_low" "Low count geometry, used for pricing before quote authenticates the full range" (.slice length.limb0 0 26),
    instruction "destination_low" "Low destination geometry, used only after successful quote" (.slice destination.limb0 0 26),
    instruction "source_low" "Low RAM source geometry, used only after successful quote" (.slice source.limb0 0 26),
    instruction "base_gas_failed" "Canonical insufficient-base-gas flag" (.lessThan #[word "remaining_gas"] #[literal 3]),
    instruction "stack_short" "Canonical stack-underflow flag" (.lessThan #[word "height"] #[literal 3]),
    instruction "stack_tall" "Canonical invalid-height flag" (.lessThan #[literal 1024] #[word "height"]),
    instruction "gas_and_stack" "Base gas and minimum-height admission"
      (.fieldMul ((literal 1).xor (word "base_gas_failed")) ((literal 1).xor (word "stack_short"))),
    instruction "base_active" "Canonical admission before reading copy operands"
      (.fieldMul (word "gas_and_stack") ((literal 1).xor (word "stack_tall")))] ++
    priceInstructions (word "length_low") ++ lengthNonzero ++ #[
    instruction "price_failed" "Canonical insufficient-complete-copy-price flag" (.lessThan #[word "remaining_gas"] #[word "copy_price"]),
    instruction "price_active" "The complete byte-copy charge is affordable"
      (.fieldMul (word "base_active") ((literal 1).xor (word "price_failed"))),
    instruction "gas_after_price" "Modular candidate, discarded when the price is unaffordable" (.sub64 (word "remaining_gas") (word "copy_price") none),
    instruction "quote_gas" "Authenticate memory expansion with zero gas when price is inactive" (.fieldMul (word "price_active") (word "gas_after_price")),
    instruction "after_memory" "Canonical successful memory-quote admission"
      (.fieldMul (word "price_active") ((literal 1).xor (word "quote_failed"))),
    instruction "destination_active" "Destination operand is needed for a nonempty quote"
      (.fieldMul (word "price_active") nonempty)]
  let mut maximum := destination
  if ram then
    instructions := instructions.push (instruction "source_above_destination" "Full-width maximum for authenticating both RAM endpoints"
      (.lessThan destination.toArray source.toArray))
    for limb in [:4] do
      instructions := instructions.push (instruction s!"maximum_change_{limb}" "Selected complete EVM-word endpoint limb"
        (.fieldMul (word "source_above_destination")
          ((destination.toArray[limb]?.getD (literal 0)).xor (source.toArray[limb]?.getD (literal 0)))))
    let limbAt := fun limb => (destination.toArray[limb]?.getD (literal 0)).xor (word s!"maximum_change_{limb}")
    maximum := ⟨limbAt 0, limbAt 1, limbAt 2, limbAt 3⟩
  let mut strictOkay := literal 1
  if strict then
    instructions := instructions ++ #[
      instruction "source_too_large" "Canonical complete source offset versus returndata length"
        (.lessThan #[size, literal 0, literal 0, literal 0] source.toArray),
      instruction "strict_remaining" "Modular available bytes, used only for an admitted source offset" (.sub64 size source.limb0 none),
      instruction "strict_length_failed" "Canonical returndata-tail bound failure"
        (.lessThan #[word "strict_remaining"] #[word "length_low"]),
      instruction "strict_okay" "A valid returndata offset and complete in-bounds copy"
        (.fieldMul ((literal 1).xor (word "source_too_large")) ((literal 1).xor (word "strict_length_failed")))]
    strictOkay := word "strict_okay"
  instructions := instructions ++ #[
    instruction "performed" "The current opcode actually executes after all checks"
      (.fieldMul (word "after_memory") strictOkay),
    instruction "launched" "Only a performed nonempty copy touches data through the engine"
      (.fieldMul (word "performed") nonempty)]
  let mut assertions := #[Assertion.range (word "quote_failed") 1, .range (word "quote_gas_next") 32,
    .range (word "quote_extent") 21]
  if !ram then
    instructions := instructions.push (instruction "source_active" "Authenticate every external-source operand after memory admission"
      (.fieldMul (word "after_memory") (if strict then literal 1 else nonempty)))
  let mut descriptorActive := literal 0
  if hasDescriptor then
    descriptorActive := word "source_active"
    instructions := instructions ++ #[
      instruction "descriptor_end" "Modular descriptor endpoint; overflow is excluded when active" (.add64 base size none),
      instruction "descriptor_wrap" "Canonical descriptor-end overflow flag" (.lessThan #[word "descriptor_end"] #[base]),
      instruction "descriptor_space_pair" "Namespace root polynomial" (.fieldMul space (space.xor (literal 2))),
      instruction "descriptor_owner_overlap" "Exact OR for descriptor/current-frame alias"
        (.and64 space (owner.xor (word "frame"))),
      instruction "descriptor_alias" "Canonical descriptor/current-frame alias"
        (.isZero64 (((space.xor owner).xor (word "frame")).xor (word "descriptor_owner_overlap"))),
      instruction "active_descriptor_alias" "Only an active descriptor imposes its alias restriction"
        (.fieldMul descriptorActive (word "descriptor_alias"))]
    assertions := assertions ++ #[
      .fieldMul descriptorActive (word "descriptor_wrap") (literal 0),
      .fieldMul descriptorActive (word "descriptor_space_pair") (literal 0),
      .fieldMul (word "active_descriptor_alias") size (literal 0)]
  let sourceActive := if ram then word "destination_active" else word "source_active"
  let mut sourceAddress := word "source_low"
  let mut validSource := word "length_low"
  if !ram then
    if strict then
      instructions := instructions.push (instruction "source_candidate" "Modular returndata physical address, ignored if execution fails" (.add64 base source.limb0 none))
      sourceAddress := word "source_candidate"
    else
      instructions := instructions ++ #[
        instruction "source_inside" "Canonical complete source offset versus slice length"
          (.lessThan source.toArray #[size, literal 0, literal 0, literal 0]),
        instruction "source_remaining" "Modular source remainder, ignored for an out-of-range offset" (.sub64 size source.limb0 none),
        instruction "short_source" "Canonical minimum-prefix selector" (.lessThan #[word "source_remaining"] #[word "length_low"]),
        instruction "minimum_change" "Selected available source bytes"
          (.fieldMul (word "short_source") ((word "source_remaining").xor (word "length_low"))),
        instruction "valid_source" "Actual valid prefix, zero for a wholly out-of-range source"
          (.fieldMul (word "source_inside") ((word "length_low").xor (word "minimum_change"))),
        instruction "source_candidate" "Modular source address, ignored for a wholly out-of-range source" (.add64 base source.limb0 none)]
      let sourceEnd := if hasDescriptor then word "descriptor_end" else size
      instructions := instructions.push (instruction "source_address_change" "Select the safe physical endpoint for whole-source padding"
        (.fieldMul (word "source_inside") ((word "source_candidate").xor sourceEnd)))
      sourceAddress := sourceEnd.xor (word "source_address_change")
      validSource := word "valid_source"
  let mut backward := literal 0
  if ram then
    instructions := instructions ++ #[
      instruction "ram_source_end" "Complete low-geometry source endpoint" (.add64 (word "source_low") (word "length_low") (some false)),
      instruction "destination_above_source" "First overlap-direction condition" (.lessThan #[word "source_low"] #[word "destination_low"]),
      instruction "destination_below_source_end" "Second overlap-direction condition" (.lessThan #[word "destination_low"] #[word "ram_source_end"]),
      instruction "copy_backward" "Backward copy for a higher overlapping RAM destination"
        (.fieldMul (word "destination_above_source") (word "destination_below_source_end"))]
    backward := word "copy_backward"
  let packedPrice := (word "copy_price").xor (literal (3 * 2 ^ 32))
  instructions := instructions ++ #[
    instruction "hot_candidate" "Modular candidate; all its effects are gated by performed" (.sub64 (word "hot") packedPrice none),
    instruction "height_candidate" "Candidate consumed-stack height" (.slice (word "hot_candidate") 32 11),
    instruction "pc_candidate" "Modular candidate successor PC" (.add64 (word "pc") (literal 1) none),
    instruction "pc_no_wrap" "Canonical PC increment admission" (.lessThan #[word "pc"] #[literal (2 ^ 64 - 1)]),
    instruction "pc_change" "Keep PC on real failure; retain completed execution's actual successor"
      (.fieldMul (word "performed") ((word "pc_candidate").xor (word "pc"))),
    instruction "cold_hot_change" "Keep height and extent on failure; otherwise retain completed effects"
      (.fieldMul (word "performed") ((((word "hot").xor (word "remaining_gas")).xor
        ((word "height_candidate").scale (2 ^ 32))).xor ((word "quote_extent").scale (2 ^ 43)))),
    instruction "top_index" "Modular original destination-operand index" (.sub64 (word "height") (literal 1) none),
    instruction "source_index" "Modular original source-operand index" (.sub64 (word "height") (literal 2) none),
    instruction "length_index" "Modular original length-operand index" (.sub64 (word "height") (literal 3) none),
    instruction "pc_low" "Successor byte position in the padded code block" (.slice (word "pc") 0 5),
    instruction "fetched" "Successor byte, authenticated exactly when the current opcode executes"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "launch_owner" "Source owner only for a launched data job" (.fieldMul (word "launched") owner),
    instruction "launch_space" "Source namespace only for a launched data job" (.fieldMul (word "launched") space),
    instruction "launch_source" "Source address only for a launched data job" (.fieldMul (word "launched") sourceAddress),
    instruction "launch_target" "Target address only for a launched data job" (.fieldMul (word "launched") (word "destination_low")),
    instruction "launch_length" "Zero-byte cursor on genuine failure" (.fieldMul (word "launched") (word "length_low")),
    instruction "launch_valid" "Valid prefix only for a launched data job" (.fieldMul (word "launched") validSource),
    instruction "launch_backward" "Direction only for a launched data job" (.fieldMul (word "launched") backward)]
  let next := OpcodeDefined.fragment "next_opcode" (word "fetched")
  instructions := instructions ++ next.instructions
  assertions := assertions ++ next.assertions ++ #[
    .fieldMul (word "performed") ((literal 1).xor (word "pc_no_wrap")) (literal 0),
    .fieldMul (word "performed") next.isDefined (literal 0)]
  let (lengthChecks, lengthGuards, lengthTime) := gatedTimestamp "length" (word "base_active") (word "length_time")
  let (destinationChecks, destinationGuards, destinationTime) := gatedTimestamp "destination" (word "destination_active") (word "destination_time")
  let (sourceChecks, sourceGuards, sourceTime) := gatedTimestamp "source" sourceActive (word "source_time")
  let (codeChecks, codeGuards, codeTime) := gatedTimestamp "code" (word "performed") (word "code_time")
  instructions := instructions ++ lengthChecks ++ destinationChecks ++ sourceChecks ++ codeChecks
  assertions := assertions ++ lengthGuards ++ destinationGuards ++ sourceGuards ++ codeGuards
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let finalHot := ((word "hot").xor (word "remaining_gas")).xor (word "cold_hot_change")
  let finalPC := (word "pc").xor (word "pc_change")
  let mut receives := #[control (literal kind.opcode) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "top_index") (word "destination_time") destination,
    memory 3 (word "frame") (word "source_index") (word "source_time") source,
    memory 3 (word "frame") (word "length_index") (word "length_time") length,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[
    memory 3 (word "frame") (word "top_index") destinationTime destination,
    memory 3 (word "frame") (word "source_index") sourceTime source,
    memory 3 (word "frame") (word "length_index") lengthTime length,
    memory 5 (word "code") codeIndex codeTime (Word256.ofPrefix "code_word"),
    sliceCursor (word "run") (word "clock") (word "clock_next") (word "launch_space") (word "launch_owner")
      (word "launch_source") (word "frame") (word "launch_target") (word "launch_length") (word "launch_valid") (word "launch_backward"),
    savedControl (word "run") (word "clock") (literal 65536) (word "frame") (word "code") finalPC finalHot (word "code_size")]
  if hasDescriptor then
    let (checks, guards, timestamp) := gatedTimestamp "descriptor" descriptorActive (word "descriptor_time")
    instructions := instructions ++ checks
    assertions := assertions ++ guards
    receives := receives.push (memory 4 (word "frame") (literal (if strict then 0x101 else 0x100)) (word "descriptor_time") descriptor)
    sends := sends.push (memory 4 (word "frame") (literal (if strict then 0x101 else 0x100)) timestamp descriptor)
  return {
    name := s!"opcode_{kind.label}_pessimistic"
    inputs := executionInputs ++ limbInputs "code_word" "Padded successor code block" ++
      limbInputs "destination" "Complete destination offset" ++ limbInputs "source" "Complete source offset" ++
      limbInputs "length" "Complete byte count" ++ #[
        named "destination_time" "Previous destination-operand timestamp", named "source_time" "Previous source-operand timestamp",
        named "length_time" "Previous length-operand timestamp", named "code_time" "Previous code timestamp",
        named "quote_gas_next" "Authenticated quoted remaining gas", named "quote_extent" "Authenticated quoted extent",
        named "quote_failed" "Authenticated canonical memory-quote failure flag"] ++
      (if hasDescriptor then descriptorInputs else #[])
    instructions, assertions, receives, sends, outputs := #[]
    calls := #[{
      callee := "memory_quote"
      arguments := #[word "quote_gas", word "old_extent"] ++ maximum.toArray ++ length.toArray
      results := #[word "quote_gas_next", word "quote_extent", word "quote_failed"] }] }

def components : Except String (Array Source) := do
  let mut result := #[]
  for kind in #[Kind.memory, .code, .calldata, .returndata] do
    result := result ++ #[successful kind false, successful kind true, pessimistic kind]
  result := result ++ #[← empty false, ← empty true]
  return result

end ZkEvm.WordDsl.CopyOpcodes
