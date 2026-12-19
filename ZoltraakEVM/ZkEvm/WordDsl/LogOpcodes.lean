import ZkEvm.WordDsl.LogProtocol
import ZkEvm.WordDsl.CopyProtocol
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.OpcodeDefined

/-! Four pooled direct-word LOG0–LOG4 clients. Existing copy completion
resumes the cached successor; the rare body shares every real source failure
and completed-LOG/undefined-successor case. No byte gets a separate fault body.
The count scope is conditional cold102 data until actual root admission binds it.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.LogOpcodes
open StackStep

inductive Mode where
  | empty | within | grow | pessimistic
  deriving DecidableEq

private def Mode.label : Mode → String
  | .empty => "empty" | .within => "within" | .grow => "grow" | .pessimistic => "pessimistic"

private def bounds (value : Word256) : Array Assertion :=
  #[.range value.limb0 26,.equal value.limb1 (literal 0),
    .equal value.limb2 (literal 0),.equal value.limb3 (literal 0)]

private def nonzeroWord (registerPrefix : String) (value : Word256) : Array Instruction × Expr := Id.run do
  let mut result := value.limb0
  let mut instructions := #[]
  for index in [1:4] do
    let next := value.toArray[index]?.getD (literal 0)
    instructions := instructions.push (instruction s!"{registerPrefix}_overlap_{index}"
      "Conjunction for an exact full-256-bit nonempty test" (.and64 result next))
    result := (result.xor next).xor (word s!"{registerPrefix}_overlap_{index}")
  instructions := instructions.push (instruction s!"{registerPrefix}_zero"
    "Canonical complete-word zero flag" (.isZero64 result))
  return (instructions,(literal 1).xor (word s!"{registerPrefix}_zero"))

private def earlier (name : String) (record : Array Expr) (at : Nat) : Instruction :=
  instruction name "Actual active timestamp is strict; inactive masked timestamp is zero"
    (.sub64 (record[at]?.getD (literal 0)) (word "clock") (some true))

def build (mode : Mode) : Except String Source := do
  let rare := mode == .pessimistic
  let empty := mode == .empty
  let grow := mode == .grow
  let opcode := word "source_opcode"
  let family ← OpcodeSet.fragment "log_opcode" opcode #[0xa0,0xa1,0xa2,0xa3,0xa4]
  let length := if empty then Word256.zero else Word256.ofPrefix "length"
  let offset := if empty then Word256.zero else Word256.ofPrefix "offset"
  let count := word "log_count"
  let performed := if rare then word "performed" else literal 1
  let base := if rare then word "base_active" else literal 1
  let lengthActive := if rare then word "length_active" else literal 1
  let offsetActive := if empty then literal 0 else if rare then word "offset_active" else literal 1
  let launch := if empty then literal 0 else if rare then word "launch" else literal 1
  let activeCount := if rare then word "active_count" else count
  let scalarLength := if empty then literal 0 else word "length_low"
  let scalarOffset := if empty then literal 0 else word "offset_low"
  let context := LogProtocol.maskedPair "context_access" base
    (StorageContext.history (word "storage_context_time")) (StorageContext.history (word "clock"))
  let lengthAccess := LogProtocol.maskedPair "length_access" lengthActive
    (memory 3 (word "frame") (word "length_index") (word "length_time") length)
    (memory 3 (word "frame") (word "length_index") (word "clock") length)
  let offsetAccess := LogProtocol.maskedPair "offset_access" offsetActive
    (memory 3 (word "frame") (word "offset_index") (word "offset_time") offset)
    (memory 3 (word "frame") (word "offset_index") (word "clock") offset)
  let mut inputs := executionInputs ++ #[named "source_opcode" "Actual LOG0 through LOG4 dispatch"] ++
    StorageContext.inputs ++ limbInputs "code_word" "Actual successor code only when LOG is performed" ++
    (if empty then #[] else limbInputs "offset" "Full EVM offset" ++ limbInputs "length" "Full EVM byte count") ++ #[
      named "offset_time" "Prior offset stamp only for an active nonempty quote",
      named "length_time" "Prior count-operand stamp after stack/static admission",
      named "code_time" "Prior successor-code stamp only for a performed LOG",
      named "log_count" "Actual transaction-scoped log occurrence count",
      named "count_time" "Prior count-KV timestamp",
      named "metadata_time" "One actual prior timestamp for all six metadata cells",
      named "trail_top" "Actual global owned journal top when performed",
      named "previous_frontier" "Actual global journal frontier when performed",
      named "journal_time" "One actual stamp of the reserved zero triple",
      named "next_owner" "Actual nonrollback allocator only for a nonempty snapshot",
      named "snapshot_final_clock" "Explicit declaration upper bound, not a RAM history"]
  for index in [:4] do
    inputs := inputs ++ limbInputs s!"topic_{index}" s!"Actual topic {index}; inactive advice has no history" ++
      #[named s!"topic_time_{index}" s!"Prior timestamp of active topic {index}"]
  for cell in [:6] do
    inputs := inputs ++ limbInputs s!"metadata_previous_{cell}" s!"Actual old metadata cell {cell}"
  if rare then inputs := inputs ++ #[named "memory_gas" "Actual memory_quote gas result",
    named "memory_extent" "Actual memory_quote extent result",named "memory_failed" "Actual memory_quote failure flag"]
  else if grow then inputs := inputs.push (named "memory_gas" "Actual successful memory_expand gas result")
  let mut instructions := family.instructions ++ #[
    instruction "remaining_gas" "Incoming packed gas" (.slice (word "hot") 0 32),
    instruction "height" "Incoming packed stack height" (.slice (word "hot") 32 11),
    instruction "old_extent" "Incoming paid memory words" (.slice (word "hot") 43 21),
    instruction "topic_count" "LOG dispatch low bits, exactly zero through four" (.slice opcode 0 3),
    instruction "popped" "Offset, count and the actual number of topics" (.add64 (word "topic_count") (literal 2) (some false)),
    instruction "topic_price" "Integer 375 gas per topic" (.narrowMul21 (word "topic_count") (literal 375)),
    instruction "base_price" "Base 375 plus the exact topic charge" (.add64 (word "topic_price") (literal 375) (some false)),
    instruction "clock_next" "Owned copy begins after this positive timestamp" (.add64 (word "clock") (literal 1) (some false)),
    instruction "positive_clock" "Masked inactive zero stamps precede this visit" (.sub64 (word "clock") (literal 1) (some false)),
    instruction "pc_low" "Successor byte position" (.slice (word "pc") 0 5),
    instruction "offset_index" "Top slot; ignored on an inactive read" (.sub64 (word "height") (literal 1) none),
    instruction "length_index" "Second slot; ignored on an inactive read" (.sub64 (word "height") (literal 2) none)] ++
    StorageContext.decodeInstructions
  if !empty then instructions := instructions ++ #[
    instruction "length_low" "Provisional low count, complete only after successful full quote" (.slice length.limb0 0 26),
    instruction "offset_low" "Provisional low offset, complete only after successful full quote" (.slice offset.limb0 0 26)]
  instructions := instructions ++ #[
    instruction "byte_price" "Eight gas per checked byte" (.fixedShift scalarLength 3 .left),
    instruction "opcode_price" "Complete bounded LOG gas price" (.add64 (word "base_price") (word "byte_price") (some false)),
    instruction "gas_candidate" "Modular candidate before conditional admission" (.sub64 (word "remaining_gas") (word "opcode_price") none)]
  let mut assertions := family.assertions
  let mut calls : Array Call := #[]
  if rare then
    let (checks,nonempty) := nonzeroWord "length" length
    instructions := instructions ++ checks ++ #[
      instruction "base_gas_failed" "Actual gas below base and topic price" (.lessThan #[word "remaining_gas"] #[word "base_price"]),
      instruction "stack_short" "Actual LOG argument underflow" (.lessThan #[word "height"] #[word "popped"]),
      instruction "stack_tall" "Actual stack above 1024" (.lessThan #[literal 1024] #[word "height"]),
      instruction "stack_ok" "Both stack bounds before context access"
        (.fieldMul ((literal 1).xor (word "stack_short")) ((literal 1).xor (word "stack_tall"))),
      instruction "base_active" "Only gas/stack admission permits context access"
        (.fieldMul (word "stack_ok") ((literal 1).xor (word "base_gas_failed"))),
      instruction "length_active" "Static LOG fails before reading its byte count"
        (.fieldMul base ((literal 1).xor StorageContext.isStatic)),
      instruction "price_failed" "Gas below provisional complete price" (.lessThan #[word "remaining_gas"] #[word "opcode_price"]),
      instruction "price_active" "Only writable funded attempts issue real quote operands"
        (.fieldMul lengthActive ((literal 1).xor (word "price_failed"))),
      instruction "offset_active" "An offset is required only for a nonempty funded attempt"
        (.fieldMul (word "price_active") nonempty),
      instruction "quote_gas" "No unadmitted gas enters the quote" (.fieldMul (word "price_active") (word "gas_candidate"))]
    for limb in [:4] do instructions := instructions ++ #[
      instruction s!"quote_count_{limb}" "Full count argument or inactive zero"
        (.fieldMul (word "price_active") (length.toArray[limb]?.getD (literal 0))),
      instruction s!"quote_offset_{limb}" "Full nonempty offset argument or inactive zero"
        (.fieldMul offsetActive (offset.toArray[limb]?.getD (literal 0)))]
    instructions := instructions ++ #[
      instruction "performed" "The actual full quote decides whether effects happen"
        (.fieldMul (word "price_active") ((literal 1).xor (word "memory_failed"))),
      instruction "launch" "Only performed nonempty LOG owns a snapshot" (.fieldMul performed nonempty),
      instruction "active_count" "An inactive count imposes no value/history premise" (.fieldMul performed count),
      instruction "extent_change" "A failed LOG preserves paid extent"
        (.fieldMul performed ((word "old_extent").xor (word "memory_extent")))]
    assertions := assertions ++ #[.range (word "memory_failed") 1,.range (word "memory_gas") 32,.range (word "memory_extent") 21]
    calls := #[{callee := "memory_quote", arguments := #[word "quote_gas",word "old_extent"] ++
      (Word256.ofPrefix "quote_offset").toArray ++ (Word256.ofPrefix "quote_count").toArray,
      results := #[word "memory_gas",word "memory_extent",word "memory_failed"]}]
  else
    instructions := instructions ++ #[
      instruction "height_next" "Successful LOG consumes every argument" (.sub64 (word "height") (word "popped") (some false)),
      instruction "top_bound" "Incoming stack height at most 1024" (.sub64 (word "height") (literal 1) (some false)),
      instruction "gas_after_price" "The complete immediate price is funded" (.sub64 (word "remaining_gas") (word "opcode_price") (some false))]
    assertions := assertions ++ #[.range (word "top_bound") 10,.equal StorageContext.isStatic (literal 0)]
    if !empty then
      assertions := assertions ++ bounds length ++ bounds offset
      instructions := instructions ++ #[
        instruction "nonempty_length" "Optimistic nonempty conformation" (.sub64 scalarLength (literal 1) (some false)),
        instruction "range_end" "Complete bounded byte endpoint" (.add64 scalarOffset scalarLength (some false)),
        instruction "rounded_end" "Round paid memory up to words" (.add64 (word "range_end") (literal 31) (some false)),
        instruction "required_extent" "Exact requested word extent" (.slice (word "rounded_end") 5 59),
        instruction "memory_domain" (if grow then "The extent really grows" else "All bytes are already paid")
          (if grow then .sub64 (word "old_extent") (word "required_extent") (some true)
           else .sub64 (word "old_extent") (word "required_extent") (some false))]
      if grow then
        assertions := assertions ++ #[.range (word "required_extent") 21,.range (word "memory_gas") 32]
        calls := #[{callee := "memory_expand",arguments := #[word "gas_after_price",word "old_extent"] ++
          offset.toArray ++ length.toArray,results := #[word "memory_gas",word "required_extent"]}]
  let finalExtent := if rare then (word "old_extent").xor (word "extent_change")
    else if grow then word "required_extent" else word "old_extent"
  let finalGas := if rare then literal 0 else if grow then word "memory_gas" else word "gas_after_price"
  if rare then instructions := instructions ++ #[
    instruction "active_popped" "Failed LOG leaves stack height unchanged" (.fieldMul performed (word "popped")),
    instruction "height_next" "Consume arguments only when performed" (.sub64 (word "height") (word "active_popped") (some false))]
  instructions := instructions ++ #[
    instruction "pc_next" "Only a performed LOG advances PC" (.add64 (word "pc") performed (some false)),
    instruction "count_next" "Exact reversible occurrence-count increment" (.add64 activeCount performed (some false)),
    instruction "count_twice" "Integer low count times two" (.fixedShift activeCount 1 .left),
    instruction "count_four" "Integer low count times four" (.fixedShift activeCount 2 .left),
    instruction "metadata_base" "Six words per occurrence, without F64 multiplication" (.add64 (word "count_twice") (word "count_four") (some false)),
    instruction "trail_next" "One coupled kind17 undo entry only when performed" (.add64 (word "trail_top") performed (some false)),
    instruction "allocator_next" "Only a nonempty snapshot advances the actual allocator" (.add64 (word "next_owner") launch (some false)),
    instruction "allocator_positive" "A real snapshot owner is nonzero" (.sub64 (word "next_owner") launch (some false)),
    instruction "snapshot_owner" "Zero owner for empty/failed jobs" (.fieldMul launch (word "next_owner")),
    instruction "copy_source_owner" "No RAM source for an empty/failed job" (.fieldMul launch (word "frame")),
    instruction "copy_source_address" "No offset truncation before actual memory admission" (.fieldMul launch scalarOffset),
    instruction "copy_length" "Only a performed complete byte count reaches copy" (.fieldMul launch scalarLength),
    instruction "length_rounded" "Exact safe rounding of the scalar candidate" (.add64 scalarLength (literal 31) (some false)),
    instruction "length_words" "Snapshot payload in whole RAM words" (.slice (word "length_rounded") 5 59),
    instruction "snapshot_words" "No declaration for an empty/failed copy" (.fieldMul launch (word "length_words")),
    instruction "snapshot_limit" "Mask inactive declaration bound" (.fieldMul launch (word "snapshot_final_clock")),
    instruction "snapshot_start" "Mask inactive declaration start" (.fieldMul launch (word "clock")),
    instruction "snapshot_clock_order" "Actual declaration bound does not precede allocation"
      (.sub64 (word "snapshot_limit") (word "snapshot_start") (some false))]
  assertions := assertions ++ #[.range activeCount 32,.range (word "count_next") 32,.range (word "snapshot_words") 21]
  instructions := instructions ++ context.instructions ++ lengthAccess.instructions ++ offsetAccess.instructions ++ #[
    earlier "context_time_order" context.receives 4,earlier "length_time_order" lengthAccess.receives 4,
    earlier "offset_time_order" offsetAccess.receives 4]
  let mut receives := #[control opcode (word "clock") (word "pc") (word "hot"),
    context.receives,lengthAccess.receives,offsetAccess.receives]
  let mut sends := #[context.sends,lengthAccess.sends,offsetAccess.sends]
  let mut topicWords := #[]
  for index in [:4] do
    let selector := (#[0xa0,0xa1,0xa2,0xa3,0xa4]).foldl
      (fun result byte => if byte > 0xa0 + index then result.xor (family.selector byte) else result) (literal 0)
    let active := if rare then word s!"topic_active_{index}" else selector
    if rare then instructions := instructions.push (instruction s!"topic_active_{index}"
      "Actual topic count and performed flag determine this read" (.fieldMul performed selector))
    instructions := instructions.push (instruction s!"topic_index_{index}" "Modular unused index is masked away"
      (.sub64 (word "height") (literal (3 + index)) none))
    let value := Word256.ofPrefix s!"topic_{index}"
    let record := LogProtocol.maskedPair s!"topic_access_{index}" active
      (memory 3 (word "frame") (word s!"topic_index_{index}") (word s!"topic_time_{index}") value)
      (memory 3 (word "frame") (word s!"topic_index_{index}") (word "clock") value)
    instructions := instructions ++ record.instructions ++ #[earlier s!"topic_time_order_{index}" record.receives 4]
    receives := receives.push record.receives
    sends := sends.push record.sends
    topicWords := topicWords.push (LogProtocol.payload record.receives)
  let countAccess := LogProtocol.maskedPair "count_access" performed
    (LogProtocol.countHistory (word "count_time") count)
    (LogProtocol.countHistory (word "clock") (word "count_next"))
  let headAccess := LogProtocol.maskedPair "head_access" performed
    (JournalProtocol.head (word "run") (word "previous_frontier") (word "trail_top"))
    (JournalProtocol.head (word "run") (word "clock") (word "trail_next"))
  let allocator := LogProtocol.maskedPair "allocator_access" launch
    #[literal 27,word "next_owner"] #[literal 27,word "allocator_next"]
  instructions := instructions ++ countAccess.instructions ++ headAccess.instructions ++ allocator.instructions ++ #[
    earlier "count_time_order" countAccess.receives 10,
    instruction "head_frontier_order" "Actual frontier may equal but not follow the append clock"
      (.sub64 (word "clock") (headAccess.receives[2]?.getD (literal 0)) (some false))]
  receives := receives ++ #[countAccess.receives,headAccess.receives,allocator.receives]
  sends := sends ++ #[countAccess.sends,headAccess.sends,allocator.sends]
  let oldTriple := JournalProtocol.triple (word "run") (word "trail_top") (word "journal_time")
    Word256.zero Word256.zero Word256.zero
  let newTriple := JournalProtocol.triple (word "run") (word "trail_top") (word "clock")
    LogProtocol.undoHeader Word256.zero ⟨count,literal 0,literal 0,literal 0⟩
  for cell in [:3] do
    let record := LogProtocol.maskedPair s!"journal_access_{cell}" performed
      (oldTriple[cell]?.getD #[]) (newTriple[cell]?.getD #[])
    instructions := instructions ++ record.instructions ++ #[earlier s!"journal_time_order_{cell}" record.receives 4]
    receives := receives.push record.receives
    sends := sends.push record.sends
  let metadata := LogProtocol.metadataValue (word "snapshot_owner") (word "copy_length") (word "topic_count") topicWords
  for cell in [:6] do
    instructions := instructions.push (instruction s!"metadata_index_{cell}" "Actual six-cell event coordinate"
      (.add64 (word "metadata_base") (literal cell) (some false)))
    let record := LogProtocol.maskedPair s!"metadata_access_{cell}" performed
      (memory 21 (word "run") (word s!"metadata_index_{cell}") (word "metadata_time") (Word256.ofPrefix s!"metadata_previous_{cell}"))
      (memory 21 (word "run") (word s!"metadata_index_{cell}") (word "clock") (metadata[cell]?.getD Word256.zero))
    instructions := instructions ++ record.instructions ++ #[earlier s!"metadata_time_order_{cell}" record.receives 4]
    receives := receives.push record.receives
    sends := sends.push record.sends
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let code := LogProtocol.maskedPair "code_access" performed
    (memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word"))
    (memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word"))
  instructions := instructions ++ code.instructions ++ #[earlier "code_time_order" code.receives 4,
    instruction "fetched" "Only actual performed successor bytes reach dispatch"
      (.codeByte (LogProtocol.payload code.receives).toArray ((word "pc_low").xor (literal 31)))]
  let defined := OpcodeDefined.fragment "log_successor" (word "fetched")
  instructions := instructions ++ defined.instructions
  assertions := assertions ++ defined.assertions ++
    (if rare then #[.fieldMul performed defined.isDefined (literal 0)]
     else #[.equal defined.isDefined (literal 1)])
  -- maskPair has matched arities; a one-way demand uses a zero/actual pair,
  -- and the zero receive is itself balanced by a zero send below.
  let demand := LogProtocol.maskedPair "snapshot_demand" launch
    #[literal 0,literal 0,literal 0,literal 0,literal 0,literal 0]
    #[literal 5,literal 0,word "run",word "next_owner",word "snapshot_words",word "snapshot_final_clock"]
  instructions := instructions ++ demand.instructions
  receives := receives ++ #[code.receives,demand.receives]
  sends := sends ++ #[code.sends,Array.replicate 6 (literal 0),demand.sends,
    CopyProtocol.sliceCursor (word "run") (word "clock") (word "clock_next") (literal 0)
      (word "copy_source_owner") (word "copy_source_address") (word "snapshot_owner")
      (literal 0) (word "copy_length") (word "copy_length") (literal 0),
    CopyProtocol.savedControl (word "run") (word "clock") (if rare then literal 65536 else word "fetched")
      (word "frame") (word "code") (word "pc_next")
      ((finalGas.xor ((word "height_next").scale (2 ^ 32))).xor (finalExtent.scale (2 ^ 43))) (word "code_size")]
  return {name := s!"opcode_family_LOG0_0xA0_to_LOG4_0xA4_{mode.label}",inputs,instructions,assertions,
    outputs := #[],receives,sends,calls}

def components : Except String (Array Source) := do
  return #[← build .empty,← build .within,← build .grow,← build .pessimistic]

end ZkEvm.WordDsl.LogOpcodes
