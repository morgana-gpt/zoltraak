import ZkEvm.WordDsl.CopyProtocol
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.AccountProtocol
import ZkEvm.WordDsl.StorageJournal
import ZkEvm.WordDsl.OpcodeDefined

/-! EXTCODECOPY reads the original target's current account metadata. It
never invokes CALL delegation resolution. Account access and byte-copy gas
are integer charges paid before an actual shared copy job begins. -/
set_option autoImplicit false
namespace ZkEvm.WordDsl.ExternalCodeCopy
open StackStep CopyProtocol

private def target : JournalProtocol.Owner160 :=
  ⟨word "address_0", word "address_1", word "target_high"⟩

private def scope : Expr := word "transaction_scope"
private def metadata : Word256 := ⟨word "account_nonce", word "account_code_owner",
  word "account_code_size_exists", word "account_persistent_epoch"⟩
private def metadataInputs : Array NamedWord := #[
  named "account_nonce" "Actual target account nonce in metadata key 2",
  named "account_code_owner" "Original target code owner; no delegation resolution",
  named "account_code_size_exists" "Original code size in low 32 bits and existence at bit 32",
  named "account_persistent_epoch" "Actual target persistent epoch; account histories still use block scope zero",
  named "account_metadata_time" "Previous target metadata timestamp"]

private def earlier (name : String) : Instruction :=
  instruction s!"{name}_difference" s!"{name} is strictly earlier than the current opcode"
    (.sub64 (word name) (word "clock") (some true))

private def geometryBounds (value : Word256) : Array Assertion :=
  #[.range value.limb0 26, .equal value.limb1 (literal 0),
    .equal value.limb2 (literal 0), .equal value.limb3 (literal 0)]

private def contextInstructions : Array Instruction := #[
  instruction "target_high" "Target address bits 128 through 159; upper operand bits are ignored"
    (.slice (word "address_2") 0 32),
  instruction "transaction_scope" "Transaction scope bits 33 through 63 of the actual cold frame context"
    (.slice (word "storage_owner_scope_flags") 33 31)]

/-- Scaling by two is an unreduced bit shift at the admitted word-count
width; the addition is integer addition. There is no field scale by three. -/
private def priceInstructions (length accessPrice : Expr) : Array Instruction := #[
  instruction "rounded_length" "Complete checked byte count plus 31"
    (.add64 length (literal 31) (some false)),
  instruction "copy_words" "Complete ceil(byte count / 32), including its possible bit 21"
    (.slice (word "rounded_length") 5 59),
  instruction "copy_word_price" "Integer three times the rounded word count"
    (.add64 (word "copy_words") ((word "copy_words").scale 2) (some false)),
  instruction "copy_price" "Integer account access price plus word price; no three-gas opcode base"
    (.add64 accessPrice (word "copy_word_price") (some false))]

private def sourceInstructions (source : Word256) (size : Expr) : Array Instruction := #[
  instruction "source_inside" "Full 256-bit source offset is below the original code size"
    (.lessThan source.toArray #[size,literal 0,literal 0,literal 0]),
  instruction "source_remaining" "Modular remainder, used only for an in-range source offset"
    (.sub64 size source.limb0 none),
  instruction "short_source" "Available source prefix is shorter than the requested count"
    (.lessThan #[word "source_remaining"] #[word "length_low"]),
  instruction "minimum_change" "Choose the smaller of the available prefix and requested count"
    (.fieldMul (word "short_source") ((word "source_remaining").xor (word "length_low"))),
  instruction "valid_source" "Zero valid bytes for every out-of-range full-width source offset"
    (.fieldMul (word "source_inside") ((word "length_low").xor (word "minimum_change"))),
  instruction "source_address_change" "Clamp a wholly out-of-range source to the safe original-code end"
    (.fieldMul (word "source_inside") (source.limb0.xor size))]

private def optimistic (empty grows cold : Bool) : Source := Id.run do
  let address := Word256.ofPrefix "address"
  let destination := Word256.ofPrefix "destination"
  let source := Word256.ofPrefix "source"
  let length := if empty then Word256.zero else Word256.ofPrefix "length"
  let accessPrice := literal (if cold then 2600 else 100)
  let view := AccountProtocol.decodeMetadata "account" metadata
  let price := if empty then accessPrice else word "copy_price"
  let packedPrice := price.xor (literal (4 * 2 ^ 32))
  let inputs := executionInputs ++ limbInputs "code_word" "Authenticated executing-program successor block" ++
    limbInputs "address" "Complete target-account address operand" ++
    (if empty then #[] else limbInputs "destination" "Complete RAM destination operand" ++
      limbInputs "source" "Complete original-code source offset" ++ limbInputs "length" "Complete byte count") ++
    StorageContext.inputs ++ #[named "address_time" "Previous target-address stack timestamp",
      named "length_time" "Previous byte-count stack timestamp", named "code_time" "Previous successor-code timestamp",
      named "account_warm_time" "Previous target warmth timestamp"] ++
    (if empty then #[] else metadataInputs ++ #[named "destination_time" "Previous destination stack timestamp",
      named "source_time" "Previous source-offset stack timestamp"]) ++
    (if cold then StorageJournal.inputs else #[]) ++
    (if grows then #[named "expanded_gas" "Remaining gas authenticated by memory_expand"] else #[])
  let mut instructions := contextInstructions ++ (if empty then #[] else
    priceInstructions length.limb0 accessPrice ++ #[
      instruction "length_low" "Admitted nonempty byte count, retained without truncation"
        (.slice length.limb0 0 26),
      instruction "positive_length" "Nonempty successful conformation" (.sub64 length.limb0 (literal 1) (some false))]) ++ #[
    instruction "clock_next" "First engine or next-opcode timestamp; no overflow"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Address after the authenticated successor fetch; no overflow"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_charged" "Immediate account/copy charge and four consumed stack cells"
      (.sub64 (word "hot") packedPrice (some false)),
    instruction "gas_after_price" "Gas before immediate memory charging" (.slice (word "hot_charged") 0 32),
    instruction "height_next" "Stack height after all four arguments" (.slice (word "hot_charged") 32 11),
    instruction "address_index" "Original top index; bounds the complete incoming height"
      (.add64 (word "height_next") (literal 3) (some false)),
    instruction "old_extent" "Previously paid RAM extent" (.slice (word "hot") 43 21),
    earlier "address_time", earlier "length_time", earlier "code_time", earlier "account_warm_time"] ++
    StorageContext.historyInstructions
  let carries := ((word "hot").xor (packedPrice.xor (literal (2 ^ 64 - 1)))).xor (word "hot_charged")
  let mut assertions := #[Assertion.range (word "address_index") 10,
    .and64 carries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43))]
  if !empty then
    instructions := instructions ++ view.instructions ++ sourceInstructions source view.codeSize ++ #[
      instruction "destination_index" "Original destination stack index"
        (.add64 (word "height_next") (literal 2) (some false)),
      instruction "source_index" "Original source-offset stack index"
        (.add64 (word "height_next") (literal 1) (some false)),
      instruction "range_end" "Exact destination plus count; no overflow"
        (.add64 destination.limb0 length.limb0 (some false)),
      instruction "rounded_end" "Exact byte end plus 31; no overflow"
        (.add64 (word "range_end") (literal 31) (some false)),
      instruction "required_extent" "Complete required extent before its 21-bit admission"
        (.slice (word "rounded_end") 5 59),
      earlier "destination_time", earlier "source_time", earlier "account_metadata_time"]
    assertions := assertions ++ geometryBounds destination ++ geometryBounds length ++ view.assertions
    if grows then
      instructions := instructions.push (instruction "growth_difference" "A growing conformation strictly increases the extent"
        (.sub64 (word "old_extent") (word "required_extent") (some true)))
      assertions := assertions ++ #[.range (word "required_extent") 21, .range (word "expanded_gas") 32]
    else instructions := instructions.push (instruction "within_difference" "Complete destination range is already paid"
      (.sub64 (word "old_extent") (word "required_extent") (some false)))
  if cold then instructions := instructions ++ StorageJournal.instructions
  instructions := instructions ++ #[
    instruction "pc_low" "Successor coordinate in its padded code block" (.slice (word "pc") 0 5),
    instruction "fetched" "Actual successor byte of the executing code"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31)))]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let gasNext := if grows then word "expanded_gas" else word "gas_after_price"
  let extentNext := if grows then word "required_extent" else word "old_extent"
  let hotNext := (((word "hot_charged").xor (word "gas_after_price")).xor gasNext).xor
    (((word "old_extent").xor extentNext).scale (2 ^ 43))
  let mut receives := #[control (literal 0x3c) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "address_index") (word "address_time") address,
    memory 3 (word "frame") (word "height_next") (word "length_time") length,
    memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word"),
    StorageContext.history (word "storage_context_time"),
    AccountProtocol.warmth target scope (word "account_warm_time") (literal (if cold then 0 else 1))]
  let mut sends := #[
    memory 3 (word "frame") (word "address_index") (word "clock") address,
    memory 3 (word "frame") (word "height_next") (word "clock") length,
    memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word"),
    StorageContext.history (word "clock"),
    AccountProtocol.warmth target scope (word "clock") (literal 1)]
  if !empty then
    receives := receives ++ #[memory 3 (word "frame") (word "destination_index") (word "destination_time") destination,
      memory 3 (word "frame") (word "source_index") (word "source_time") source,
      AccountProtocol.field target 2 (word "account_metadata_time") metadata]
    sends := sends ++ #[memory 3 (word "frame") (word "destination_index") (word "clock") destination,
      memory 3 (word "frame") (word "source_index") (word "clock") source,
      AccountProtocol.field target 2 (word "clock") metadata,
      sliceCursor (word "run") (word "clock") (word "clock_next") (literal 5) view.codeOwner
        (view.codeSize.xor (word "source_address_change")) (word "frame") destination.limb0 length.limb0
        (word "valid_source") (literal 0),
      savedControl (word "run") (word "clock") (word "fetched") (word "frame") (word "code")
        (word "pc_next") hotNext (word "code_size")]
  else sends := sends.push (control (word "fetched") (word "clock_next") (word "pc_next") hotNext)
  if cold then
    receives := receives ++ StorageJournal.receives
    sends := sends ++ #[JournalProtocol.head (word "run") (word "clock") (word "journal_top_next")] ++
      JournalProtocol.triple (word "run") (word "journal_top") (word "clock")
        (JournalProtocol.header target (literal 14) scope) Word256.zero Word256.zero
  let suffix := s!"{if empty then "empty" else if grows then "grow" else "within"}_{if cold then "cold" else "warm"}"
  return {
    name := s!"opcode_EXTCODECOPY_0x3C_{suffix}"
    inputs, instructions, assertions, receives, sends, outputs := #[]
    calls := if !grows then #[] else #[{
      callee := "memory_expand"
      arguments := #[word "gas_after_price",word "old_extent"] ++ destination.toArray ++ length.toArray
      results := #[gasNext,extentNext] : Call}] }

/-- Cached masks are source fragments, never resource service components. -/
private structure ResourceMasks where
  instructions : Array Instruction := #[]
  cache : Std.HashMap String Expr := {}

private def mask (state : ResourceMasks) (active value : Expr) (name role : String) : ResourceMasks × Expr := Id.run do
  if value.terms.isEmpty then return (state, active.scale value.constant)
  let key := s!"{(Lean.toJson active).compress}|{(Lean.toJson value).compress}"
  if let some previous := state.cache[key]? then return (state,previous)
  let result := word s!"active_{name}"
  return ({
    instructions := state.instructions.push (instruction s!"active_{name}"
      s!"{role}; zero outside the checked branch" (.fieldMul active value))
    cache := state.cache.insert key result },result)

private def maskTuple (initial : ResourceMasks) (active : Expr) (registerPrefix : String)
    (labels : Array String) (tuple : Array Expr) : ResourceMasks × Array Expr := Id.run do
  let mut state := initial
  let mut values := #[]
  for index in [:tuple.size] do
    let label := labels[index]?.getD s!"coordinate_{index}"
    let (next,value) := mask state active (tuple[index]?.getD (literal 0)) s!"{registerPrefix}_{label}" s!"{registerPrefix} {label}"
    state := next
    values := values.push value
  return (state,values)

private def memoryLabels : Array String := #["channel","namespace","owner","index","time","limb0","limb1","limb2","limb3"]
private def kvLabels : Array String := #["channel","kind","owner_low","owner_middle","owner_high","scope",
  "key0","key1","key2","key3","time","limb0","limb1","limb2","limb3"]

private def nonemptyInstructions : Array Instruction := Id.run do
  let limbs := (Word256.ofPrefix "length").toArray
  let mut instructions := #[]
  let mut combined := limbs[0]?.getD (literal 0)
  for index in [1:4] do
    let next := limbs[index]?.getD (literal 0)
    instructions := instructions.push (instruction s!"length_overlap_{index}" "Conjunction for the exact full-count OR"
      (.and64 combined next))
    combined := (combined.xor next).xor (word s!"length_overlap_{index}")
  return instructions.push (instruction "length_zero" "Canonical zero test of all four byte-count limbs" (.isZero64 combined))

/-- One body for genuine current failure or an actual completed copy followed
by an undefined byte. Every inactive history tuple is wholly zero. -/
def pessimistic : Source := Id.run do
  let address := Word256.ofPrefix "address"
  let destination := Word256.ofPrefix "destination"
  let source := Word256.ofPrefix "source"
  let length := Word256.ofPrefix "length"
  let nonempty := (literal 1).xor (word "length_zero")
  let base := word "base_active"
  let performed := word "performed"
  let launched := word "launched"
  let journal := word "journal_active"
  let accessPrice := (literal 2600).xor ((word "active_warm").scale (Nat.xor 2600 100))
  let mut instructions := contextInstructions ++ #[
    instruction "clock_positive" "Failure visits also start at a positive clock" (.sub64 (word "clock") (literal 1) (some false)),
    instruction "clock_next" "First engine timestamp or empty failure completion" (.add64 (word "clock") (literal 1) (some false)),
    instruction "remaining_gas" "Incoming gas field" (.slice (word "hot") 0 32),
    instruction "height" "Incoming complete stack-height field" (.slice (word "hot") 32 11),
    instruction "old_extent" "Incoming paid RAM extent" (.slice (word "hot") 43 21),
    instruction "base_gas_failed" "Minimum possible access cost is unavailable" (.lessThan #[word "remaining_gas"] #[literal 100]),
    instruction "stack_short" "All four argument positions must exist" (.lessThan #[word "height"] #[literal 4]),
    instruction "stack_tall" "Incoming height cannot exceed 1024" (.lessThan #[literal 1024] #[word "height"]),
    instruction "gas_and_stack" "Minimum-gas and minimum-height admission"
      (.fieldMul ((literal 1).xor (word "base_gas_failed")) ((literal 1).xor (word "stack_short"))),
    instruction "base_active" "Actual account access has a valid complete stack"
      (.fieldMul (word "gas_and_stack") ((literal 1).xor (word "stack_tall"))),
    instruction "active_warm" "Actual warmth only when its account read is active" (.fieldMul base (word "account_warm")),
    instruction "access_failed" "Actual warm/cold access cost exceeds remaining gas"
      (.lessThan #[word "remaining_gas"] #[accessPrice]),
    instruction "length_active" "The actual count is needed after access-gas admission"
      (.fieldMul base ((literal 1).xor (word "access_failed"))),
    instruction "length_low" "Low count geometry for candidate pricing; full count is still quoted" (.slice length.limb0 0 26),
    instruction "destination_low" "Low destination used only after successful full-width quote" (.slice destination.limb0 0 26)] ++
    priceInstructions (word "length_low") accessPrice ++ nonemptyInstructions ++ #[
    instruction "price_failed" "Candidate complete copy charge exceeds the available gas"
      (.lessThan #[word "remaining_gas"] #[word "copy_price"]),
    instruction "price_active" "Access and copy-word candidate are both funded"
      (.fieldMul (word "length_active") ((literal 1).xor (word "price_failed"))),
    instruction "gas_after_price" "Modular gas candidate, discarded if unaffordable"
      (.sub64 (word "remaining_gas") (word "copy_price") none),
    instruction "quote_gas" "Only funded candidate gas can authorize a memory quote"
      (.fieldMul (word "price_active") (word "gas_after_price")),
    instruction "destination_active" "A nonempty memory quote needs the complete destination"
      (.fieldMul (word "price_active") nonempty),
    instruction "performed" "Actual execution after full-width memory-quote admission"
      (.fieldMul (word "price_active") ((literal 1).xor (word "quote_failed"))),
    instruction "launched" "Only an actual nonempty execution reads original code metadata"
      (.fieldMul performed nonempty),
    instruction "journal_active" "Only actual cold execution appends an undo entry"
      (.fieldMul performed ((literal 1).xor (word "active_warm"))),
    instruction "metadata_flags_active" "Complete packed metadata word only for an actual nonempty copy"
      (.fieldMul launched (word "account_code_size_exists")),
    instruction "account_code_size" "Original target code length decoded after active metadata admission"
      (.slice (word "metadata_flags_active") 0 32)] ++ sourceInstructions source (word "account_code_size") ++ #[
    instruction "launch_owner" "Original code owner for an actual data job" (.fieldMul launched (word "account_code_owner")),
    instruction "launch_source" "Clamped physical source for an actual data job"
      (.fieldMul launched ((word "account_code_size").xor (word "source_address_change"))),
    instruction "launch_destination" "RAM destination only for an actual data job" (.fieldMul launched (word "destination_low")),
    instruction "launch_length" "Actual byte count, otherwise an explicit zero-byte job" (.fieldMul launched (word "length_low")),
    instruction "launch_valid" "Valid source prefix, otherwise zero" (.fieldMul launched (word "valid_source")),
    instruction "height_candidate" "Modular candidate height after consuming four operands"
      (.sub64 (word "height") (literal 4) none),
    instruction "height_change" "Retain the actual net height effect only on performed execution"
      (.fieldMul performed ((word "height").xor (word "height_candidate"))),
    instruction "extent_change" "Retain actual quoted memory only on performed execution"
      (.fieldMul performed ((word "old_extent").xor (word "quote_extent"))),
    instruction "pc_candidate" "Modular candidate address after the fetched successor" (.add64 (word "pc") (literal 1) none),
    instruction "pc_wrap" "Actual successor fetch cannot wrap its address" (.isZero64 ((word "pc").xor (literal (2 ^ 64 - 1)))),
    instruction "pc_change" "Only performed execution advances the PC"
      (.fieldMul performed ((word "pc").xor (word "pc_candidate"))),
    instruction "address_index" "Modular top address position; inactive tuples are zero"
      (.sub64 (word "height") (literal 1) none),
    instruction "destination_index" "Modular destination argument position" (.sub64 (word "height") (literal 2) none),
    instruction "source_index" "Modular source argument position" (.sub64 (word "height") (literal 3) none),
    instruction "length_index" "Modular count argument position" (.sub64 (word "height") (literal 4) none),
    instruction "pc_low" "Successor coordinate in the padded executing-code block" (.slice (word "pc") 0 5),
    instruction "fetched" "Successor byte authenticated only when the current opcode performs"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31)))]
  let next := OpcodeDefined.fragment "next_opcode" (word "fetched")
  instructions := instructions ++ next.instructions
  let mut assertions := next.assertions ++ #[Assertion.range (word "active_warm") 1,
    .range (word "metadata_flags_active") 33, .range (word "quote_failed") 1,
    .range (word "quote_gas_next") 32, .range (word "quote_extent") 21,
    .fieldMul performed (word "pc_wrap") (literal 0),
    .fieldMul performed next.isDefined (literal 0)]
  -- These products already exist in the arithmetic phase; resource
  -- projection reuses their carriers instead of committing duplicates.
  let cache := fun (active value : Expr) => s!"{(Lean.toJson active).compress}|{(Lean.toJson value).compress}"
  let initialCache := ((({} : Std.HashMap String Expr)
    |>.insert (cache base (word "account_warm")) (word "active_warm"))
    |>.insert (cache launched (word "account_code_size_exists")) (word "metadata_flags_active"))
    |>.insert (cache launched (word "account_code_owner")) (word "launch_owner")
  let mut masks : ResourceMasks := { cache := initialCache }
  let mut receives := #[control (literal 0x3c) (word "clock") (word "pc") (word "hot")]
  let mut sends := #[]
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let histories := #[
    ("address", base, word "address_time", memory 3 (word "frame") (word "address_index") (word "address_time") address,
      memory 3 (word "frame") (word "address_index") (word "clock") address, memoryLabels),
    ("length", word "length_active", word "length_time", memory 3 (word "frame") (word "length_index") (word "length_time") length,
      memory 3 (word "frame") (word "length_index") (word "clock") length, memoryLabels),
    ("destination", word "destination_active", word "destination_time", memory 3 (word "frame") (word "destination_index") (word "destination_time") destination,
      memory 3 (word "frame") (word "destination_index") (word "clock") destination, memoryLabels),
    ("source", launched, word "source_time", memory 3 (word "frame") (word "source_index") (word "source_time") source,
      memory 3 (word "frame") (word "source_index") (word "clock") source, memoryLabels),
    ("context", base, word "storage_context_time", StorageContext.history (word "storage_context_time"),
      StorageContext.history (word "clock"), memoryLabels),
    ("warmth", base, word "account_warm_time", AccountProtocol.warmth target scope (word "account_warm_time") (word "account_warm"),
      AccountProtocol.warmth target scope (word "clock") ((word "active_warm").xor journal), kvLabels),
    ("metadata", launched, word "account_metadata_time", AccountProtocol.field target 2 (word "account_metadata_time") metadata,
      AccountProtocol.field target 2 (word "clock") metadata, kvLabels),
    ("code", performed, word "code_time", memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word"),
      memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word"), memoryLabels)]
  for (label,active,oldTime,before,after,labels) in histories do
    instructions := instructions.push (instruction s!"{label}_earlier" s!"Canonical strict {label} timestamp comparison"
      (.lessThan #[oldTime] #[word "clock"]))
    assertions := assertions.push (.fieldMul active ((literal 1).xor (word s!"{label}_earlier")) (literal 0))
    let (nextMasks,beforeTuple) := maskTuple masks active s!"{label}_before" labels before
    let (nextMasks,afterTuple) := maskTuple nextMasks active s!"{label}_after" labels after
    masks := nextMasks
    receives := receives.push beforeTuple
    sends := sends.push afterTuple
  let (state,activeRun) := mask masks journal (word "run") "journal_run" "Journal run"
  let (state,activeTop) := mask state journal (word "journal_top") "journal_top" "Journal top"
  let (state,activeFrontier) := mask state journal (word "journal_frontier") "journal_frontier" "Journal head timestamp"
  let (state,activeClock) := mask state journal (word "clock") "journal_clock" "Journal append timestamp"
  let (state,activePrior) := mask state journal (word "journal_time") "journal_prior_time" "Previous common journal-cell timestamp"
  masks := state
  masks := {masks with instructions := masks.instructions ++ #[
    instruction "journal_frontier_difference" "Masked head timestamp is no later than masked append time"
      (.sub64 activeClock activeFrontier (some false)),
    instruction "journal_prior_successor" "Strict prior time only on the active cold branch"
      (.add64 activePrior journal (some false)),
    instruction "journal_time_difference" "Active triple is strictly earlier; inactive compares zeros"
      (.sub64 activeClock (word "journal_prior_successor") (some false)),
    instruction "journal_top_next" "Nonoverflowing active top increment; inactive remains zero"
      (.add64 activeTop journal (some false))] }
  let header := JournalProtocol.header target (literal 14) scope
  let mut activeHeader := #[]
  for index in [:4] do
    let (state,value) := mask masks journal (header.toArray[index]?.getD (literal 0)) s!"journal_header_{index}" "Warmth undo header limb"
    masks := state
    activeHeader := activeHeader.push value
  receives := receives.push #[journal.scale 21,activeRun,activeFrontier,activeTop]
  sends := sends.push #[journal.scale 21,activeRun,activeClock,word "journal_top_next"]
  for cell in [:3] do
    receives := receives.push (#[journal,journal.scale (8+cell),activeRun,activeTop,activePrior] ++ Word256.zero.toArray)
    sends := sends.push (#[journal,journal.scale (8+cell),activeRun,activeTop,activeClock] ++
      (if cell == 0 then activeHeader else Word256.zero.toArray))
  let mut quoteDestination := #[]
  let mut quoteLength := #[]
  for index in [:4] do
    let (state,value) := mask masks (word "destination_active") (destination.toArray[index]?.getD (literal 0))
      s!"quote_destination_{index}" "Complete memory-quote destination limb"
    masks := state
    quoteDestination := quoteDestination.push value
    let (state,value) := mask masks (word "price_active") (length.toArray[index]?.getD (literal 0))
      s!"quote_length_{index}" "Complete memory-quote byte-count limb"
    masks := state
    quoteLength := quoteLength.push value
  let hotNext := (((word "hot").xor (word "remaining_gas")).xor ((word "height_change").scale (2 ^ 32))).xor
    ((word "extent_change").scale (2 ^ 43))
  sends := sends ++ #[sliceCursor (word "run") (word "clock") (word "clock_next") (literal 5)
      (word "launch_owner") (word "launch_source") (word "frame") (word "launch_destination")
      (word "launch_length") (word "launch_valid") (literal 0),
    savedControl (word "run") (word "clock") (literal 65536) (word "frame") (word "code")
      ((word "pc").xor (word "pc_change")) hotNext (word "code_size")]
  return {
    name := "opcode_EXTCODECOPY_0x3C_pessimistic"
    inputs := executionInputs ++ limbInputs "code_word" "Executing successor block, authenticated only when performed" ++
      limbInputs "address" "Complete target address" ++ limbInputs "destination" "Complete destination" ++
      limbInputs "source" "Complete original-code offset" ++ limbInputs "length" "Complete count" ++ StorageContext.inputs ++
      metadataInputs ++ StorageJournal.inputs ++ #[named "address_time" "Previous address timestamp",
        named "destination_time" "Previous destination timestamp", named "source_time" "Previous source timestamp",
        named "length_time" "Previous count timestamp", named "code_time" "Previous successor-code timestamp",
        named "account_warm_time" "Previous warmth timestamp", named "account_warm" "Actual warmth if account access is active",
        named "quote_gas_next" "Actual memory-quote gas result", named "quote_extent" "Actual memory-quote extent",
        named "quote_failed" "Actual memory-quote canonical failure"]
    instructions := instructions ++ masks.instructions
    assertions, receives, sends, outputs := #[]
    calls := #[{
      callee := "memory_quote"
      arguments := #[word "quote_gas",word "old_extent"] ++ quoteDestination ++ quoteLength
      results := #[word "quote_gas_next",word "quote_extent",word "quote_failed"] : Call}] }

def components : Array Source :=
  #[optimistic true false false, optimistic true false true,
    optimistic false false false, optimistic false false true,
    optimistic false true false, optimistic false true true,pessimistic]

end ZkEvm.WordDsl.ExternalCodeCopy
