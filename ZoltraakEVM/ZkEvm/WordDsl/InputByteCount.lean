import ZkEvm.WordDsl.BytePrefix

/-! Count bytes in an admitted immutable-input view, without copying it.
Request 119 owns the view; cursor 120 is private; completion 121 retains
the owner, original byte start and complete length. Each step reads one
actual namespace-2 cell and preserves its value at a later timestamp.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.InputByteCount
open StackStep

/-- Eight byte lanes independently mark their nonzero values. No addition
crosses a byte boundary in the marker construction. Three bounded integer
folds then sum the eight one-bit marks. -/
private def nonzeroBytes64 (registerPrefix : String) (value : Expr) :
    Array Instruction × Expr := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localInstruction := fun suffix role operation =>
    instruction s!"{registerPrefix}_{suffix}" role operation
  let mut instructions := #[
    localInstruction "low_seven" "Low seven bits of each of eight independent bytes"
      (.and64 value (literal 0x7f7f7f7f7f7f7f7f)),
    localInstruction "raised" "Set each high bit when its low seven source bits are nonzero"
      (.add64 (localWord "low_seven") (literal 0x7f7f7f7f7f7f7f7f) (some false)),
    localInstruction "overlap" "Conjunction for the exact OR with the original byte high bits"
      (.and64 (localWord "raised") value),
    localInstruction "high_marks" "Exactly one high-bit mark for every nonzero byte"
      (.and64 (((localWord "raised").xor value).xor (localWord "overlap"))
        (literal 0x8080808080808080)),
    localInstruction "byte_marks" "Move the eight marks to the low bit of their byte lanes"
      (.slice (localWord "high_marks") 7 57)]
  let mut sum := localWord "byte_marks"
  for shift in #[32,16,8] do
    instructions := instructions ++ #[
      localInstruction s!"folded_high_{shift}" "Higher byte groups for the next bounded fold"
        (.slice sum shift (64 - shift)),
      localInstruction s!"folded_sum_{shift}" "Integer byte-count fold without a 64-bit carry"
        (.add64 sum (localWord s!"folded_high_{shift}") (some false))]
    sum := localWord s!"folded_sum_{shift}"
  instructions := instructions.push (localInstruction "count" "Number of nonzero bytes, zero through eight"
    (.slice sum 0 8))
  return (instructions,localWord "count")

/-- One pure implementation for every prefix length in 0..32. BytePrefix
already checks the complete count, including the special endpoint 32.
Zeroed excluded bytes cannot contribute to the nonzero count. -/
def countPrefix : Source := Id.run do
  let data := Word256.ofPrefix "data"
  let prefixMask := BytePrefix.boundedFragment "selected_prefix" (word "prefix_bytes")
  let mut instructions := prefixMask.instructions
  let mut counts := #[]
  for limb in [:4] do
    let masked := s!"selected_word_{limb}"
    instructions := instructions.push (instruction masked "Actual word restricted to the selected byte prefix"
      (.and64 (data.toArray[limb]?.getD (literal 0))
        (prefixMask.result.toArray[limb]?.getD (literal 0))))
    let (countInstructions,count) := nonzeroBytes64 s!"byte_count_{limb}" (word masked)
    instructions := instructions ++ countInstructions
    counts := counts.push count
  instructions := instructions ++ #[
    instruction "low_pair_count" "Nonzero bytes in the two low limbs"
      (.add64 (counts[0]?.getD (literal 0)) (counts[1]?.getD (literal 0)) (some false)),
    instruction "high_pair_count" "Nonzero bytes in the two high limbs"
      (.add64 (counts[2]?.getD (literal 0)) (counts[3]?.getD (literal 0)) (some false)),
    instruction "nonzero_bytes" "Complete nonzero count in the selected prefix"
      (.add64 (word "low_pair_count") (word "high_pair_count") (some false)),
    instruction "prefix_count_margin" "The nonzero count does not exceed the actual prefix length"
      (.sub64 (word "prefix_bytes") (word "nonzero_bytes") (some false))]
  return {
    name := "helper_input_nonzero_prefix"
    inputs := limbInputs "data" "Actual input word, in little-endian EVM limb order" ++
      #[named "prefix_bytes" "Complete selected prefix length, from zero through 32"]
    instructions, assertions := prefixMask.assertions
    outputs := #[⟨"nonzero_bytes","Number of selected nonzero bytes",word "nonzero_bytes"⟩]
    receives := #[],sends := #[]
    callable := some ⟨"input_nonzero_prefix",data.toArray ++ #[word "prefix_bytes"]⟩
    returns := #[word "nonzero_bytes"] }

private def viewInputs : Array NamedWord := #[
  named "run" "Execution identifier owning this count request",
  named "count_ticket" "Unique count-job identity supplied by its actual caller",
  named "clock" "Actual current count-job timestamp",
  named "input_owner" "Admitted immutable namespace-2 source owner",
  named "source_start" "Original complete byte start retained through the job",
  named "total_length" "Complete requested byte count, below 2^24"]

def request (clock length : Expr) : Array Expr :=
  #[literal 119,word "run",word "count_ticket",clock,word "input_owner",
    word "source_start",length]

private def cursor (clock index byteOffset remaining nonzero : Expr) : Array Expr :=
  #[literal 120,word "run",word "count_ticket",clock,word "input_owner",
    word "source_start",index,byteOffset,remaining,word "total_length",nonzero]

def completion (clock length zeros nonzeros : Expr) : Array Expr :=
  #[literal 121,word "run",word "count_ticket",clock,word "input_owner",
    word "source_start",length,zeros,nonzeros]

def beginEmpty : Source := {
  name := "input_byte_count_begin_empty"
  inputs := viewInputs.filter (fun input => input.name != "total_length")
  instructions := #[instruction "clock_next" "Empty count completion advances without a source read"
    (.add64 (word "clock") (literal 1) (some false))]
  assertions := #[],outputs := #[]
  receives := #[request (word "clock") (literal 0)]
  sends := #[completion (word "clock_next") (literal 0) (literal 0) (literal 0)] }

def beginNonempty : Source := {
  name := "input_byte_count_begin_nonempty"
  inputs := viewInputs
  instructions := #[
    instruction "length_positive" "A nonempty job has a strictly positive complete length"
      (.sub64 (word "total_length") (literal 1) (some false)),
    instruction "source_end" "The complete selected byte range has no unsigned wrap"
      (.add64 (word "source_start") (word "total_length") (some false)),
    instruction "source_index" "Physical cell containing the original byte start"
      (.slice (word "source_start") 5 59),
    instruction "source_byte" "Byte position of the original start inside that cell"
      (.slice (word "source_start") 0 5),
    instruction "clock_next" "First source read follows the actual request timestamp"
      (.add64 (word "clock") (literal 1) (some false))]
  assertions := #[.range (word "total_length") 24],outputs := #[]
  receives := #[request (word "clock") (word "total_length")]
  sends := #[cursor (word "clock_next") (word "source_index") (word "source_byte")
    (word "total_length") (literal 0)] }

/-- Full steps leave a positive remainder; a final step consumes exactly
the remaining bytes. Prefix calls share the same authenticated raw cell. -/
def step (last : Bool) : Source := Id.run do
  let data := Word256.ofPrefix "data"
  let endByte := if last then word "end_byte" else literal 32
  let mut instructions := #[
    instruction "clock_next" "Read completion strictly advances the actual job timestamp"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "prior_time_order" "The actual input-cell timestamp is strictly before this read"
      (.sub64 (word "prior_time") (word "clock") (some true)),
    instruction "remaining_positive" "Every active cell step consumes at least one byte"
      (.sub64 (word "remaining") (literal 1) (some false)),
    instruction "available" "Selected suffix capacity in this physical cell"
      (.sub64 (literal 32) (word "source_byte") (some false)),
    instruction "remaining_bound" "Remaining byte count cannot exceed the original request"
      (.sub64 (word "total_length") (word "remaining") (some false)),
    instruction "count_before_bound" "Accumulated nonzero count cannot exceed the request length"
      (.sub64 (word "total_length") (word "nonzero_before") (some false)),
    instruction "cell_nonzero" "Subtract the omitted prefix from the selected end prefix"
      (.sub64 (word "prefix_after") (word "prefix_before") (some false)),
    instruction "nonzero_after" "Add this cell's actual nonzero count without overflow"
      (.add64 (word "nonzero_before") (word "cell_nonzero") (some false)),
    instruction "count_after_bound" "Updated count still fits the complete request"
      (.sub64 (word "total_length") (word "nonzero_after") (some false))]
  if last then
    instructions := instructions ++ #[
      instruction "final_cell_bound" "All remaining selected bytes fit this last cell"
        (.sub64 (word "available") (word "remaining") (some false)),
      instruction "end_byte" "Complete endpoint of this cell's selected bytes"
        (.add64 (word "source_byte") (word "remaining") (some false)),
      instruction "zero_bytes" "Zeros are the original byte length less the actual nonzero count"
        (.sub64 (word "total_length") (word "nonzero_after") (some false))]
  else
    instructions := instructions ++ #[
      instruction "remaining_after" "Consume the complete selected suffix of this cell"
        (.sub64 (word "remaining") (word "available") (some false)),
      instruction "more_bytes" "This conformation must leave a strictly positive remainder"
        (.sub64 (word "remaining_after") (literal 1) (some false)),
      instruction "source_index_next" "Next physical source cell, with unsigned wrap forbidden"
        (.add64 (word "source_index") (literal 1) (some false))]
  let outgoing := if last then
    completion (word "clock_next") (word "total_length") (word "zero_bytes") (word "nonzero_after")
    else cursor (word "clock_next") (word "source_index_next") (literal 0)
      (word "remaining_after") (word "nonzero_after")
  return {
    name := if last then "input_byte_count_final_cell" else "input_byte_count_more_cells"
    inputs := viewInputs ++ #[
      named "source_index" "Actual physical source cell index from the private cursor",
      named "source_byte" "Current first-byte coordinate, zero through 31",
      named "remaining" "Actual private remaining length",
      named "nonzero_before" "Actual accumulated nonzero count",
      named "prior_time" "Previous real readonly input-cell timestamp",
      named "prefix_before" "Actual pure-helper nonzero count before the selected range",
      named "prefix_after" "Actual pure-helper nonzero count at the selected range end"] ++
      limbInputs "data" "Actual immutable input cell"
    instructions
    assertions := #[.range (word "source_index") 59,.range (word "source_byte") 5,
      .range (word "remaining") 24,.range (word "total_length") 24,
      .range (word "nonzero_before") 24]
    outputs := #[]
    receives := #[cursor (word "clock") (word "source_index") (word "source_byte")
      (word "remaining") (word "nonzero_before"),
      memory 2 (word "input_owner") (word "source_index") (word "prior_time") data]
    sends := #[outgoing,memory 2 (word "input_owner") (word "source_index") (word "clock") data]
    calls := #[
      { callee := "input_nonzero_prefix",arguments := data.toArray ++ #[word "source_byte"],
        results := #[word "prefix_before"] },
      { callee := "input_nonzero_prefix",arguments := data.toArray ++ #[endByte],
        results := #[word "prefix_after"] }] }

def components : Array Source := #[countPrefix,beginEmpty,beginNonempty,step false,step true]

end ZkEvm.WordDsl.InputByteCount
