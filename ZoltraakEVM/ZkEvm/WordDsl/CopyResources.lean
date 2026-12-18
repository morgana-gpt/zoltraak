import ZkEvm.WordDsl.Copy
import ZkEvm.WordDsl.CopyProtocol

/-! Direct resource-copy protocol. A history record is
  [1, namespace, owner, wordIndex, timestamp, four little-endian limbs].
Request channels 3/17/19/20 and completion channels 6/18 retain their
existing ticket and clock meanings. Resource aliases update one history
record; there are no independent RAM read or write service components.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CopyResources
open StackStep
open CopyProtocol

inductive Alias where
  | separate | first | second
  deriving DecidableEq

private def Alias.name : Alias → String
  | .separate => "separate" | .first => "first" | .second => "second"

private def history (space owner index timestamp : Expr) (value : Word256) : Array Expr :=
  #[literal 1, space, owner, index, timestamp] ++ value.toArray

private def names (fields : Array (String × String)) : Array NamedWord :=
  fields.map fun (name, role) => named name role

private def valueAt (value : Word256) (index : Nat) : Expr := value.toArray[index]?.getD (literal 0)

private def allowedSpace : Array Instruction × Array Assertion :=
  (#[instruction "space_pair" "First two roots of the allowed namespace polynomial"
      (.fieldMul (word "space") ((word "space").xor (literal 2)))],
   #[.fieldMul (word "space_pair") ((word "space").xor (literal 5)) (literal 0)])

private def nonalias (registerPrefix : String) (index : Expr) : Array Instruction × Expr := Id.run do
  let ownerDifference := (word "source_owner").xor (word "target_owner")
  let indexDifference := index.xor (word "target_index")
  let ownerOr := ((word "space").xor ownerDifference).xor (word s!"{registerPrefix}_owner_overlap")
  let completeOr := (ownerOr.xor indexDifference).xor (word s!"{registerPrefix}_index_overlap")
  return (#[
    instruction s!"{registerPrefix}_owner_overlap" "Exact OR of namespace and owner difference"
      (.and64 (word "space") ownerDifference),
    instruction s!"{registerPrefix}_index_overlap" "Exact OR with the address difference"
      (.and64 ownerOr indexDifference),
    instruction s!"{registerPrefix}_is_alias" "Canonical equality of complete resource addresses"
      (.isZero64 completeOr)], word s!"{registerPrefix}_is_alias")

/-- One complete target word. The alignment decomposition is checked. At
the last word only, the outgoing indices may wrap in their cursor widths.
An aliased target is represented by its source record, not a duplicate
no-op target record or a separate target advice value.
-/
private def full (alignment : Option (Fin 4)) (alias : Alias) : Source := Id.run do
  let split := alignment.isSome
  let q := alignment.getD 0
  let first := Word256.ofPrefix "source_first"
  let second := Word256.ofPrefix "source_second"
  let previous := Word256.ofPrefix "target_old"
  let mut inputs := names #[
    ("run", "Execution identifier"), ("clock", "Current copy timestamp"),
    ("space", "Source namespace: RAM 0, immutable slice 2, or code 5"),
    ("source_owner", "Source resource owner"), ("source_index", "Source word index; 59 bits"),
    ("target_owner", "RAM target owner"), ("target_index", "Target word index; 21 bits"),
    ("remaining", "Remaining full words; positive 21-bit integer"),
    ("backward", "Canonical direction bit"), ("ticket", "Subjob completion ticket"),
    ("byte_offset", "Source byte position below 32")] ++
    limbInputs "source_first" "First source word" ++
    (if split then limbInputs "source_second" "Second source word" else #[]) ++
    (if alias == .separate then limbInputs "target_old" "Previous target word" else #[]) ++
    #[named "first_time" "Previous first source timestamp"] ++
    (if split then #[named "second_time" "Previous second source timestamp"] else #[]) ++
    (if alias == .separate then #[named "target_time" "Previous independent target timestamp"] else #[])
  let (spaceInstructions, spaceAssertions) := allowedSpace
  let mut instructions := spaceInstructions ++ #[
    instruction "clock_next" "Next copy timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "remaining_next" "Consume one full target word" (.sub64 (word "remaining") (literal 1) (some false)),
    instruction "is_last" "Canonical final-iteration flag" (.isZero64 (word "remaining_next")),
    instruction "source_step" "Signed unit step modulo 2^64"
      (.add64 (word "source_index") ((literal 1).xor ((word "backward").scale (2 ^ 64 - 2))) none),
    instruction "target_step" "Signed unit target step modulo 2^64"
      (.add64 (word "target_index") ((literal 1).xor ((word "backward").scale (2 ^ 64 - 2))) none),
    instruction "source_next" "Source cursor wraps only in its 59-bit width" (.slice (word "source_step") 0 59),
    instruction "target_next" "Target cursor wraps only in its 21-bit width" (.slice (word "target_step") 0 21),
    instruction "first_difference" "Strict first source timestamp" (.sub64 (word "first_time") (word "clock") (some true))]
  let more := (literal 1).xor (word "is_last")
  let mut assertions := spaceAssertions ++ #[
    .range (word "source_index") 59, .range (word "target_index") 21,
    .range (word "remaining") 21, .range (word "backward") 1,
    .fieldMul more ((word "source_step").xor (word "source_next")) (literal 0),
    .fieldMul more ((word "target_step").xor (word "target_next")) (literal 0)]
  if alias == .separate then instructions := instructions.push (instruction "target_difference" "Strict target timestamp"
    (.sub64 (word "target_time") (word "clock") (some true)))
  if split then
    instructions := instructions ++ #[
      instruction "second_index" "Second source word without wrap" (.add64 (word "source_index") (literal 1) (some false)),
      instruction "second_difference" "Strict second source timestamp" (.sub64 (word "second_time") (word "clock") (some true))]
    assertions := assertions.push (.range (word "second_index") 59)
  let mut copied := first
  if split then
    let body := WordWindow.fragment "full_window" first second (word "byte_offset") q
    instructions := instructions ++ body.instructions
    assertions := assertions ++ body.assertions
    copied := body.result
    if q.val = 0 then
      instructions := instructions.push (instruction "nonzero_offset" "Exclude the aligned conformation"
        (.sub64 (word "byte_offset") (literal 1) (some false)))
  else assertions := assertions.push (.equal (word "byte_offset") (literal 0))
  if alias == .separate then
    let (checks, flag) := nonalias "first_address" (word "source_index")
    instructions := instructions ++ checks
    assertions := assertions.push (.equal flag (literal 0))
    if split then
      let (checks, flag) := nonalias "second_address" (word "second_index")
      instructions := instructions ++ checks
      assertions := assertions.push (.equal flag (literal 0))
  else
    assertions := assertions ++ #[.equal (word "space") (literal 0),
      .equal (word "source_owner") (word "target_owner"),
      .equal (word "target_index") (if alias == .first then word "source_index" else word "second_index")]
  let beforePacked := packedFields (word "space") (word "byte_offset") (word "target_index") (word "remaining") (word "backward")
  let afterPacked := packedFields (word "space") (word "byte_offset") (word "target_next") (word "remaining_next") (word "backward")
  let mut receives := #[fullCursor (word "run") (word "clock") (word "source_owner") (word "source_index")
    (word "target_owner") beforePacked (word "ticket"),
    history (word "space") (word "source_owner") (word "source_index") (word "first_time") first]
  let mut sends := #[fullCursor (word "run") (word "clock_next") (word "source_owner") (word "source_next")
    (word "target_owner") afterPacked (word "ticket"),
    history (word "space") (word "source_owner") (word "source_index") (word "clock") (if alias == .first then copied else first)]
  if split then
    receives := receives.push (history (word "space") (word "source_owner") (word "second_index") (word "second_time") second)
    sends := sends.push (history (word "space") (word "source_owner") (word "second_index") (word "clock") (if alias == .second then copied else second))
  if alias == .separate then
    receives := receives.push (history (literal 0) (word "target_owner") (word "target_index") (word "target_time") previous)
    sends := sends.push (history (literal 0) (word "target_owner") (word "target_index") (word "clock") copied)
  return {
    name := s!"copy_resource_full_{if split then s!"window_{q.val}" else "aligned"}_{alias.name}"
    inputs, instructions, assertions, receives, sends
    outputs := copied.toArray.mapIdx fun i value => ⟨s!"copied_{i}", "Complete new target limb", value⟩ }

def fullDone : Source := {
  name := "copy_resource_full_done"
  inputs := names #[("run", "Execution identifier"), ("clock", "Completion timestamp"),
    ("space", "Source namespace"), ("source_owner", "Source owner"), ("source_index", "Final source index"),
    ("target_owner", "Target owner"), ("target_index", "Final target index"),
    ("remaining", "Zero remaining full words"), ("backward", "Direction bit"),
    ("ticket", "Subjob completion ticket"), ("byte_offset", "Source byte position")]
  instructions := #[]
  assertions := #[.equal (word "remaining") (literal 0), .range (word "space") 3,
    .range (word "source_index") 59, .range (word "target_index") 21,
    .range (word "byte_offset") 5, .range (word "backward") 1]
  receives := #[fullCursor (word "run") (word "clock") (word "source_owner") (word "source_index") (word "target_owner")
    (packedFields (word "space") (word "byte_offset") (word "target_index") (word "remaining") (word "backward")) (word "ticket")]
  sends := #[completion (word "run") (word "ticket") (word "clock")]
  outputs := #[] }

private def fragment (zero : Bool) (alias : Alias) (sourceWords targetWords : Fin 4) : Source := Id.run do
  let first := Word256.ofPrefix "source_first"
  let second := Word256.ofPrefix "source_second"
  let old := if !zero && alias == .first then first else
    if !zero && alias == .second then second else Word256.ofPrefix "target_old"
  let separate := zero || alias == .separate
  let inputs := names #[
    ("run", "Execution identifier"), ("ticket", "Fragment completion ticket"),
    ("clock", "Current fragment timestamp"), ("space", "Source namespace"),
    ("source_owner", "Source resource owner"), ("source_index", "First source index"),
    ("source_offset", "Source byte offset below 32"), ("target_owner", "RAM target owner"),
    ("target_index", "RAM target index; 21 bits"), ("target_offset", "Target byte offset below 32"),
    ("count", "Positive target byte count"), ("valid", "Valid source bytes; no greater than count")] ++
    (if zero then #[] else limbInputs "source_first" "First source word" ++ limbInputs "source_second" "Second source word") ++
    (if separate then limbInputs "target_old" "Previous target word" else #[]) ++
    (if zero then #[] else #[named "first_time" "Previous first source timestamp",
      named "second_time" "Previous second source timestamp"]) ++
    (if separate then #[named "target_time" "Previous target timestamp"] else #[])
  let (spaceInstructions, spaceAssertions) := allowedSpace
  let mut instructions := spaceInstructions ++ #[
    instruction "clock_next" "Fragment completion timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "positive_count" "A fragment always consumes bytes" (.sub64 (word "count") (literal 1) (some false))]
  let mut assertions := spaceAssertions ++ #[.range (word "target_index") 21]
  if zero then assertions := assertions ++ #[.equal (word "valid") (literal 0), .range (word "source_offset") 5]
  else
    instructions := instructions ++ #[
      instruction "positive_valid" "Nonzero valid prefix for a source-reading fragment" (.sub64 (word "valid") (literal 1) (some false)),
      instruction "source_end" "End of the valid source window" (.add64 (word "source_offset") (word "valid") (some false)),
      instruction "second_active" "Second source is needed exactly when the valid bytes cross its boundary"
        (.lessThan #[literal 32] #[word "source_end"]),
      instruction "second_index" "Next source index modulo 2^64" (.add64 (word "source_index") (literal 1) none),
      instruction "second_no_wrap" "Canonical second-index overflow exclusion" (.lessThan #[word "source_index"] #[literal (2 ^ 64 - 1)]),
      instruction "first_difference" "Strict first source timestamp" (.sub64 (word "first_time") (word "clock") (some true)),
      instruction "second_earlier" "Canonical strict second source timestamp comparison" (.lessThan #[word "second_time"] #[word "clock"])]
    assertions := assertions ++ #[
      .fieldMul (word "second_active") ((literal 1).xor (word "second_no_wrap")) (literal 0),
      .fieldMul (word "second_active") ((literal 1).xor (word "second_earlier")) (literal 0)]
  if separate then instructions := instructions.push (instruction "target_difference" "Strict target timestamp"
    (.sub64 (word "target_time") (word "clock") (some true)))
  let body := if zero then Copy.zeroFragment "fragment" old (word "target_offset") (word "count") targetWords
    else Copy.fragment "fragment" old first second (word "source_offset") (word "target_offset") (word "count")
      (some (word "valid")) sourceWords targetWords
  instructions := instructions ++ body.instructions
  assertions := assertions ++ body.assertions
  if !zero then
    if alias == .separate then
      let (checks, flag) := nonalias "first_address" (word "source_index")
      instructions := instructions ++ checks
      assertions := assertions.push (.equal flag (literal 0))
      let (checks, flag) := nonalias "second_address" (word "second_index")
      instructions := instructions ++ checks
      assertions := assertions.push (.fieldMul (word "second_active") flag (literal 0))
    else
      assertions := assertions ++ #[.equal (word "space") (literal 0),
        .equal (word "source_owner") (word "target_owner"),
        .equal (word "target_index") (if alias == .first then word "source_index" else word "second_index")]
      if alias == .second then assertions := assertions.push (.equal (word "second_active") (literal 1))
    if alias != .second then instructions := instructions.push (instruction "second_time_change" "Advance only an active second source record"
      (.fieldMul (word "second_active") ((word "second_time").xor (word "clock"))))
  let mut receives := #[fragmentRequest (word "run") (word "ticket") (word "clock") (word "space")
    (word "source_owner") (word "source_index") (word "source_offset") (word "target_owner")
    (word "target_index") (word "target_offset") (word "count") (word "valid")]
  let mut sends := #[completion (word "run") (word "ticket") (word "clock_next")]
  if !zero then
    receives := receives ++ #[history (word "space") (word "source_owner") (word "source_index") (word "first_time") first,
      history (word "space") (word "source_owner") (word "second_index") (word "second_time") second]
    let secondTimestamp := if alias == .second then word "clock" else (word "second_time").xor (word "second_time_change")
    sends := sends ++ #[history (word "space") (word "source_owner") (word "source_index") (word "clock")
      (if alias == .first then body.result else first),
      history (word "space") (word "source_owner") (word "second_index") secondTimestamp
        (if alias == .second then body.result else second)]
  if separate then
    receives := receives.push (history (literal 0) (word "target_owner") (word "target_index") (word "target_time") old)
    sends := sends.push (history (literal 0) (word "target_owner") (word "target_index") (word "clock") body.result)
  return {
    name := s!"copy_resource_fragment_{if zero then "zero" else alias.name}_source_{if zero then 0 else sourceWords.val}_target_{targetWords.val}"
    inputs, instructions, assertions, receives, sends
    outputs := body.result.toArray.mapIdx fun i value => ⟨s!"updated_{i}", "New target limb", value⟩ }

inductive Dispatch where
  | bulkForward | bulkBackward | fragmentForward | fragmentBackward | zeroBulk
  deriving DecidableEq

private def Dispatch.name : Dispatch → String
  | .bulkForward => "bulk_forward" | .bulkBackward => "bulk_backward"
  | .fragmentForward => "fragment_forward" | .fragmentBackward => "fragment_backward"
  | .zeroBulk => "zero_bulk"

private def minimum (registerPrefix : String) (left right : Expr) : Array Instruction × Expr :=
  (#[instruction s!"{registerPrefix}_less" "Canonical unsigned minimum selector" (.lessThan #[left] #[right]),
     instruction s!"{registerPrefix}_change" "Selected unsigned minimum difference"
       (.fieldMul (word s!"{registerPrefix}_less") (left.xor right))],
   right.xor (word s!"{registerPrefix}_change"))

def dispatch (kind : Dispatch) : Source := Id.run do
  let backward := kind == .bulkBackward || kind == .fragmentBackward
  let isFragment := kind == .fragmentForward || kind == .fragmentBackward
  let zero := kind == .zeroBulk
  let direction := literal (if backward then 1 else 0)
  let inputs := names #[("run", "Execution identifier"), ("whole_ticket", "Whole-copy completion ticket"),
    ("clock", "Subjob start timestamp and unique subjob ticket"), ("space", "Source namespace"),
    ("source_owner", "Source owner"), ("source_address", "Source byte address"),
    ("target_owner", "Target RAM owner"), ("target_address", "Target byte address; 26 bits"),
    ("remaining", "Remaining byte count; 26 bits"), ("valid", "Valid source byte count; 26 bits")]
  let (spaceInstructions, spaceAssertions) := allowedSpace
  let mut instructions := spaceInstructions ++ #[
    instruction "subjob_ticket_difference" "Every subjob begins strictly after its whole-copy ticket"
      (.sub64 (word "whole_ticket") (word "clock") (some true)),
    instruction "valid_difference" "Valid bytes do not exceed remaining bytes" (.sub64 (word "remaining") (word "valid") (some false)),
    instruction "target_end" "Complete target endpoint" (.add64 (word "target_address") (word "remaining") (some false)),
    instruction "source_end" "Complete valid-source endpoint; no 64-bit wrap" (.add64 (word "source_address") (word "valid") (some false)),
    instruction "boundary" "Byte boundary at the processing end"
      (.slice (if backward then word "target_end" else word "target_address") 0 5)]
  let mut assertions := spaceAssertions ++ #[.range (word "target_address") 26,
    .range (word "remaining") 26, .range (word "valid") 26, .range (word "target_end") 26]
  if backward then assertions := assertions.push (.equal (word "valid") (word "remaining"))
  if zero then assertions := assertions.push (.equal (word "valid") (literal 0))
  let available := if backward || zero then word "remaining" else word "valid"
  instructions := instructions.push (instruction "full_words" "Complete words in the available byte range" (.slice available 5 21))
  let mut amount := (word "full_words").scale 32
  let mut validAmount := if zero then literal 0 else amount
  if isFragment then
    instructions := instructions ++ #[
      instruction "positive_remaining" "A boundary fragment must consume bytes" (.sub64 (word "remaining") (literal 1) (some false)),
      instruction "boundary_zero" "Canonical aligned-boundary flag" (.isZero64 (word "boundary")),
      instruction "short_remaining" "Canonical short-job flag" (.lessThan #[word "remaining"] #[literal 32])]
    let mut room := (word "boundary").xor ((word "boundary_zero").scale 32)
    if !backward then
      instructions := instructions.push (instruction "forward_room" "Bytes to the next target-word boundary"
        (.sub64 (literal 32) (word "boundary") (some false)))
      room := word "forward_room"
    let (checks, selected) := minimum "amount" (word "remaining") room
    instructions := instructions ++ checks
    amount := selected
    if backward then validAmount := amount
    else
      let (checks, selected) := minimum "valid_amount" (word "valid") amount
      instructions := instructions ++ checks
      validAmount := selected
    if backward then assertions := assertions.push (.fieldMul (word "boundary_zero")
      ((literal 1).xor (word "short_remaining")) (literal 0))
    else
      instructions := instructions ++ #[
        instruction "valid_zero" "Canonical no-valid-source flag" (.isZero64 (word "valid")),
        instruction "short_valid" "Canonical short-valid-prefix flag" (.lessThan #[word "valid"] #[literal 32]),
        instruction "short_nonempty_valid" "Nonempty valid prefix shorter than a word"
          (.fieldMul ((literal 1).xor (word "valid_zero")) (word "short_valid")),
        instruction "aligned_large" "Aligned jobs with at least one target word remaining"
          (.fieldMul (word "boundary_zero") ((literal 1).xor (word "short_remaining")))]
      assertions := assertions.push (.fieldMul (word "aligned_large")
        ((literal 1).xor (word "short_nonempty_valid")) (literal 0))
  else
    instructions := instructions.push (instruction "positive_words" "A full-word batch is nonempty" (.sub64 (word "full_words") (literal 1) (some false)))
    assertions := assertions.push (.equal (word "boundary") (literal 0))
  instructions := instructions ++ #[
    instruction "remaining_next" "Bytes remaining after this subjob" (.sub64 (word "remaining") amount (some false)),
    instruction "valid_next" "Valid bytes remaining after this subjob" (.sub64 (word "valid") validAmount (some false))]
  let mut nextSource := word "source_address"
  let mut nextTarget := word "target_address"
  if !backward && !zero then
    instructions := instructions.push (instruction "source_next" "Advance only by valid bytes; padding cannot wrap a source address"
      (.add64 (word "source_address") validAmount (some false)))
    nextSource := word "source_next"
  if !backward then
    instructions := instructions.push (instruction "target_next" "Forward target position after this subjob"
      (.add64 (word "target_address") amount (some false)))
    nextTarget := word "target_next"
  let mut sourceStart := word "source_address"
  let mut targetStart := word "target_address"
  if backward then
    let step := if isFragment then amount else literal 32
    instructions := instructions ++ #[
      instruction "source_start" "Highest source fragment or last complete source word" (.sub64 (word "source_end") step (some false)),
      instruction "target_start" "Highest target fragment or last complete target word" (.sub64 (word "target_end") step (some false))]
    sourceStart := word "source_start"
    targetStart := word "target_start"
  instructions := instructions ++ #[
    instruction "source_index" "First source word of this subjob" (.slice sourceStart 5 59),
    instruction "source_offset" "Source byte offset of this subjob" (.slice sourceStart 0 5),
    instruction "target_index" "First target word of this subjob" (.slice targetStart 5 21),
    instruction "target_offset" "Target byte offset of this subjob" (.slice targetStart 0 5)]
  let job := if zero then zeroCursor (word "run") (word "clock") (word "clock")
      (word "target_owner") (word "target_index") (word "full_words")
    else if isFragment then fragmentRequest (word "run") (word "clock") (word "clock") (word "space")
      (word "source_owner") (word "source_index") (word "source_offset") (word "target_owner")
      (word "target_index") (word "target_offset") amount validAmount
    else fullCursor (word "run") (word "clock") (word "source_owner") (word "source_index") (word "target_owner")
      (packedFields (word "space") (word "source_offset") (word "target_index") (word "full_words") direction) (word "clock")
  return {
    name := s!"copy_resource_dispatch_{kind.name}"
    inputs, instructions, assertions, outputs := #[]
    receives := #[sliceCursor (word "run") (word "whole_ticket") (word "clock") (word "space")
      (word "source_owner") (word "source_address") (word "target_owner") (word "target_address")
      (word "remaining") (word "valid") direction]
    sends := #[job, pendingCursor (word "run") (word "clock") (word "whole_ticket") (word "space")
      (word "source_owner") nextSource (word "target_owner") nextTarget
      (word "remaining_next") (word "valid_next") direction] }

def sliceNext : Source := {
  name := "copy_resource_slice_next"
  inputs := names #[("run", "Execution identifier"), ("job_ticket", "Completed subjob ticket"),
    ("whole_ticket", "Whole-copy completion ticket"), ("space", "Source namespace"),
    ("source_owner", "Source owner"), ("source_address", "Next source byte address"),
    ("target_owner", "Target owner"), ("target_address", "Next target byte address"),
    ("remaining", "Remaining bytes"), ("valid", "Remaining valid bytes"), ("backward", "Direction bit"),
    ("completed_clock", "Timestamp authenticated by subjob completion")]
  instructions := #[
    instruction "ticket_difference" "A pending subjob ticket is strictly inside the whole-copy lifetime"
      (.sub64 (word "whole_ticket") (word "job_ticket") (some true)),
    instruction "clock_difference" "A completed nonempty subjob advances time"
      (.sub64 (word "job_ticket") (word "completed_clock") (some true))]
  assertions := #[], outputs := #[]
  receives := #[pendingCursor (word "run") (word "job_ticket") (word "whole_ticket") (word "space")
    (word "source_owner") (word "source_address") (word "target_owner") (word "target_address")
    (word "remaining") (word "valid") (word "backward"),
    completion (word "run") (word "job_ticket") (word "completed_clock")]
  sends := #[sliceCursor (word "run") (word "whole_ticket") (word "completed_clock") (word "space")
    (word "source_owner") (word "source_address") (word "target_owner") (word "target_address")
    (word "remaining") (word "valid") (word "backward")] }

def sliceDone : Source := {
  name := "copy_resource_slice_done"
  inputs := names #[("run", "Execution identifier"), ("whole_ticket", "Whole-copy completion ticket"),
    ("clock", "Whole-copy completion timestamp"), ("space", "Source namespace"),
    ("source_owner", "Source owner"), ("source_address", "Final source byte address"),
    ("target_owner", "Target owner"), ("target_address", "Final target byte address"),
    ("remaining", "Zero remaining bytes"), ("valid", "Zero remaining valid bytes"), ("backward", "Direction bit")]
  instructions := #[], assertions := #[.equal (word "remaining") (literal 0), .equal (word "valid") (literal 0)]
  outputs := #[]
  receives := #[sliceCursor (word "run") (word "whole_ticket") (word "clock") (word "space")
    (word "source_owner") (word "source_address") (word "target_owner") (word "target_address")
    (word "remaining") (word "valid") (word "backward")]
  sends := #[completion (word "run") (word "whole_ticket") (word "clock")] }

def zeroFull : Source := {
  name := "copy_resource_zero_full"
  inputs := names #[("run", "Execution identifier"), ("ticket", "Zero-fill subjob ticket"),
    ("clock", "Current word timestamp"), ("target_owner", "RAM target owner"),
    ("target_index", "RAM target word index; 21 bits"), ("remaining", "Remaining full words; 21 bits")] ++
    limbInputs "target_old" "Previous target word" ++ #[named "target_time" "Previous target timestamp"]
  instructions := #[
    instruction "clock_next" "Next word timestamp; no overflow" (.add64 (word "clock") (literal 1) (some false)),
    instruction "remaining_next" "Consume one nonempty zero-fill word" (.sub64 (word "remaining") (literal 1) (some false)),
    instruction "is_last" "Canonical final-word flag" (.isZero64 (word "remaining_next")),
    instruction "index_step" "Complete next target index" (.add64 (word "target_index") (literal 1) (some false)),
    instruction "target_next" "Next target index in the 21-bit cursor" (.slice (word "index_step") 0 21),
    instruction "target_difference" "Strict target history timestamp" (.sub64 (word "target_time") (word "clock") (some true))]
  assertions := #[.range (word "target_index") 21, .range (word "remaining") 21,
    .fieldMul ((literal 1).xor (word "is_last")) ((word "index_step").xor (word "target_next")) (literal 0)]
  outputs := #[]
  receives := #[zeroCursor (word "run") (word "ticket") (word "clock") (word "target_owner") (word "target_index") (word "remaining"),
    history (literal 0) (word "target_owner") (word "target_index") (word "target_time") (Word256.ofPrefix "target_old")]
  sends := #[zeroCursor (word "run") (word "ticket") (word "clock_next") (word "target_owner") (word "target_next") (word "remaining_next"),
    history (literal 0) (word "target_owner") (word "target_index") (word "clock") Word256.zero] }

def zeroDone : Source := {
  name := "copy_resource_zero_done"
  inputs := names #[("run", "Execution identifier"), ("ticket", "Zero-fill subjob ticket"),
    ("clock", "Completion timestamp"), ("target_owner", "Target owner"), ("target_index", "Final target index"),
    ("remaining", "Zero remaining full words")]
  instructions := #[], assertions := #[.equal (word "remaining") (literal 0)], outputs := #[]
  receives := #[zeroCursor (word "run") (word "ticket") (word "clock") (word "target_owner") (word "target_index") (word "remaining")]
  sends := #[completion (word "run") (word "ticket") (word "clock")] }

def resume : Source := {
  name := "copy_resource_resume"
  inputs := names #[("run", "Execution identifier"), ("whole_ticket", "Whole-copy completion ticket"),
    ("dispatch", "Saved successor opcode or shared fault dispatch"), ("frame", "Saved stack/RAM owner"),
    ("code", "Saved code owner"), ("pc", "Saved successor PC"), ("hot", "Saved packed gas, height and paid extent"),
    ("code_size", "Saved semantic code size"), ("completed_clock", "Whole-copy completion timestamp")]
  instructions := #[], assertions := #[], outputs := #[]
  receives := #[savedControl (word "run") (word "whole_ticket") (word "dispatch") (word "frame")
    (word "code") (word "pc") (word "hot") (word "code_size"),
    completion (word "run") (word "whole_ticket") (word "completed_clock")]
  sends := #[#[literal 2, word "dispatch", word "run", word "completed_clock", word "frame",
    word "code", word "pc", word "hot", word "code_size"]] }

def components : Array Source := Id.run do
  let mut result := #[]
  for alias in #[Alias.separate, .first] do result := result.push (full none alias)
  for q in (#[(0 : Fin 4), 1, 2, 3]) do
    for alias in #[Alias.separate, .first, .second] do result := result.push (full (some q) alias)
  result := result.push fullDone
  for targetWords in (#[(0 : Fin 4), 1, 2, 3]) do
    result := result.push (fragment true .separate 0 targetWords)
    for sourceWords in (#[(0 : Fin 4), 1, 2, 3]) do
      for alias in #[Alias.separate, .first] do result := result.push (fragment false alias sourceWords targetWords)
      -- A second-source alias needs sourceOffset + valid > 32, while
      -- valid <= count <= 32 - targetOffset. Hence sourceOffset must be
      -- greater than targetOffset; smaller public source windows are dead.
      if sourceWords.val ≥ targetWords.val then
        result := result.push (fragment false .second sourceWords targetWords)
  for kind in #[Dispatch.bulkForward, .bulkBackward, .fragmentForward, .fragmentBackward, .zeroBulk] do
    result := result.push (dispatch kind)
  return result ++ #[sliceNext, sliceDone, zeroFull, zeroDone, resume]

end ZkEvm.WordDsl.CopyResources
