import ZkEvm.WordDsl

/-! Direct word-DSL memory charging helpers.

The paid extent is the number of 32-byte memory words already charged.
Remaining gas is below 2^32; paid extents use 21 bits. memory_expand has
empty, already-paid and growing conformations and returns successful gas and
extent. memory_quote also returns a failure flag. Its failed extent preserves
the legacy quote result and must never authorize successful execution.
Every successful growth subtracts its complete cost immediately.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Memory

private def word := Expr.word
private def literal := Expr.literal
private def named (name role : String) : NamedWord := ⟨name, role⟩
private def instruction (name role : String) (operation : Operation) : Instruction :=
  ⟨#[named name role], operation⟩
private def limbs (registerPrefix role : String) : Array NamedWord :=
  (Array.range 4).map fun index => named s!"{registerPrefix}_{index}" s!"{role}, little-endian limb {index}"
private def words (registerPrefix : String) : Array Expr :=
  (Array.range 4).map fun index => word s!"{registerPrefix}_{index}"
private def rangeInputs : Array NamedWord :=
  #[named "gas" "Remaining gas; 32 bits", named "old_extent" "Previously paid extent; 21 bits"] ++
    limbs "offset" "Requested byte offset" ++ limbs "count" "Requested byte count"
private def rangeArguments : Array Expr := #[word "gas", word "old_extent"] ++ words "offset" ++ words "count"
private def rangeBounds : Array Assertion :=
  #[.range (word "gas") 32, .range (word "old_extent") 21,
    .range (word "offset_0") 26, .range (word "count_0") 26] ++
    (Array.range 3).flatMap fun i =>
      #[.equal (word s!"offset_{i + 1}") (literal 0), .equal (word s!"count_{i + 1}") (literal 0)]
private def outputs (gas extent : Expr) : Array NamedOutput :=
  #[⟨"remaining_gas", "Gas after immediate memory charging", gas⟩,
    ⟨"paid_extent", "Paid extent in 32-byte words", extent⟩]

def admit : Source := {
  name := "frame_gas_admit"
  inputs := #[named "gas" "Initial gas below 2^32"]
  instructions := #[], assertions := #[.range (word "gas") 32]
  outputs := #[⟨"gas", "Admitted initial gas", word "gas"⟩]
  sends := #[], receives := #[]
  callable := some ⟨"frame_gas_admit", #[word "gas"]⟩
  returns := #[word "gas"] }

/-- An empty range preserves gas and paid extent, with no offset restriction. -/
def empty : Source := {
  name := "memory_empty", inputs := rangeInputs, instructions := #[]
  assertions := #[.range (word "gas") 32, .range (word "old_extent") 21] ++
    (Array.range 4).map (fun i => .equal (word s!"count_{i}") (literal 0))
  outputs := outputs (word "gas") (word "old_extent")
  sends := #[], receives := #[]
  callable := some ⟨"memory_expand", rangeArguments⟩
  returns := #[word "gas", word "old_extent"] }

/-- A nonempty range already covered by the paid extent has no extra cost. -/
def within : Source := {
  name := "memory_within", inputs := rangeInputs
  instructions := #[
    instruction "count_minus_one" "Nonempty byte count" (.sub64 (word "count_0") (literal 1) (some false)),
    instruction "range_end" "Exact requested byte end" (.add64 (word "offset_0") (word "count_0") (some false)),
    instruction "rounded_end" "Byte end rounded upward for word division" (.add64 (word "range_end") (literal 31) (some false)),
    instruction "required_extent" "Complete required extent" (.slice (word "rounded_end") 5 59),
    instruction "within_difference" "No borrow means the old extent covers the range"
      (.sub64 (word "old_extent") (word "required_extent") (some false))]
  assertions := rangeBounds
  outputs := outputs (word "gas") (word "old_extent")
  sends := #[], receives := #[]
  callable := some ⟨"memory_expand", rangeArguments⟩
  returns := #[word "gas", word "old_extent"] }

/-- Exact C(new)-C(old), where C(w)=3w+floor(w²/512).
The four offset limbs and four count limbs retain the ordinary EVM-word ABI.
Both squares are complete 42-bit integer results from the shared Narrow21
family. In particular, required extent is not truncated before its bound is
checked. The argument count is nonzero and the required extent strictly grows.
-/
def grow : Source := Id.run do
  let inputs := #[
    named "gas" "Remaining gas before expansion; 32 bits",
    named "old_extent" "Previously paid memory extent in 32-byte words; 21 bits"] ++
    limbs "offset" "Requested byte offset" ++ limbs "count" "Requested byte count"
  let instructions := #[
    instruction "count_minus_one" "Nonempty range guard; subtraction cannot borrow"
      (.sub64 (word "count_0") (literal 1) (some false)),
    instruction "range_end" "Exact byte offset plus count"
      (.add64 (word "offset_0") (word "count_0") (some false)),
    instruction "rounded_end" "Round the byte range up before division by 32"
      (.add64 (word "range_end") (literal 31) (some false)),
    instruction "new_extent" "Complete required extent; Narrow21 enforces its 21-bit bound"
      (.slice (word "rounded_end") 5 59),
    instruction "growth_difference" "Strict old extent < new extent guard; subtraction must borrow"
      (.sub64 (word "old_extent") (word "new_extent") (some true)),
    instruction "old_square" "Exact old extent square; 42 bits"
      (.narrowMul21 (word "old_extent") (word "old_extent")),
    instruction "new_square" "Exact new extent square; 42 bits"
      (.narrowMul21 (word "new_extent") (word "new_extent")),
    instruction "old_quadratic" "floor(old extent squared / 512)"
      (.slice (word "old_square") 9 33),
    instruction "new_quadratic" "floor(new extent squared / 512)"
      (.slice (word "new_square") 9 33),
    instruction "old_partial_cost" "Old quadratic cost plus one old extent"
      (.add64 (word "old_quadratic") (word "old_extent") (some false)),
    instruction "old_cost" "Full C(old extent), including the linear charge"
      (.add64 (word "old_partial_cost") ((word "old_extent").scale 2) (some false)),
    instruction "new_partial_cost" "New quadratic cost plus one new extent"
      (.add64 (word "new_quadratic") (word "new_extent") (some false)),
    instruction "new_cost" "Full C(new extent), including the linear charge"
      (.add64 (word "new_partial_cost") ((word "new_extent").scale 2) (some false)),
    instruction "expansion_cost" "Complete C(new extent)-C(old extent); no narrowing to gas width"
      (.sub64 (word "new_cost") (word "old_cost") (some false)),
    instruction "gas_next" "Remaining gas after immediately paying the complete expansion cost"
      (.sub64 (word "gas") (word "expansion_cost") (some false))]
  let mut assertions := #[Assertion.range (word "gas") 32,
    Assertion.range (word "offset_0") 26, Assertion.range (word "count_0") 26]
  for index in [1:4] do
    assertions := assertions.push (.equal (word s!"offset_{index}") (literal 0))
    assertions := assertions.push (.equal (word s!"count_{index}") (literal 0))
  return {
    name := "memory_grow"
    inputs, instructions, assertions
    callable := some ⟨"memory_expand", inputs.map (fun input => word input.name)⟩
    outputs := #[
      ⟨"remaining_gas", "Remaining gas after expansion", word "gas_next"⟩,
      ⟨"paid_extent", "New paid extent in 32-byte words", word "new_extent"⟩]
    sends := #[], receives := #[]
    returns := #[word "gas_next", word "new_extent"] }

/-- One-word growth uses one Narrow21 square; only its low nine bits enter
the charge. A dedicated smaller-square specialization is not present yet. -/
def growOne : Source := {
  name := "memory_grow_one"
  inputs := #[named "gas" "Remaining gas; 32 bits", named "old_extent" "Old paid extent; 21 bits",
    named "new_extent" "Required extent, exactly old extent plus one; 21 bits"]
  instructions := #[
    instruction "expected_extent" "Exact one-word successor" (.add64 (word "old_extent") (literal 1) (some false)),
    instruction "old_square" "Exact old-extent square from the fixed Narrow21 family"
      (.narrowMul21 (word "old_extent") (word "old_extent")),
    instruction "old_remainder" "Old squared extent modulo 512" (.slice (word "old_square") 0 9),
    instruction "linear_numerator" "Two old extents plus one" (.add64 ((word "old_extent").scale 2) (literal 1) (some false)),
    instruction "quadratic_numerator" "Exact one-word quadratic numerator"
      (.add64 (word "linear_numerator") (word "old_remainder") (some false)),
    instruction "quadratic_increment" "Rounded quadratic cost increment"
      (.slice (word "quadratic_numerator") 9 55),
    instruction "expansion_cost" "Complete one-word expansion charge"
      (.add64 (word "quadratic_increment") (literal 3) (some false)),
    instruction "gas_next" "Remaining gas after immediate charge"
      (.sub64 (word "gas") (word "expansion_cost") (some false))]
  assertions := #[.range (word "gas") 32, .range (word "new_extent") 21,
    .equal (word "new_extent") (word "expected_extent")]
  outputs := outputs (word "gas_next") (word "new_extent")
  sends := #[], receives := #[]
  callable := some ⟨"memory_grow_one", #[word "gas", word "old_extent", word "new_extent"]⟩
  returns := #[word "gas_next", word "new_extent"] }

private def quoteOutputs (gas extent failed : Expr) : Array NamedOutput :=
  #[⟨"remaining_gas", "Quoted gas; zero on failure", gas⟩,
    ⟨"quoted_extent", "Quote extent; authorizes successful execution only when failed is zero", extent⟩,
    ⟨"failed", "Canonical failure flag", failed⟩]

private def successfulQuote (implementation : Source) (suffix : String) : Source :=
  { implementation with
    name := s!"memory_quote_{suffix}"
    callable := some ⟨"memory_quote", rangeArguments⟩
    outputs := quoteOutputs (implementation.returns[0]?.getD (literal 0))
      (implementation.returns[1]?.getD (literal 0)) (literal 0)
    returns := implementation.returns.push (literal 0) }

def quoteEmpty : Source := successfulQuote empty "empty"
def quoteWithin : Source := successfulQuote within "within"
def quoteGrow : Source := successfulQuote grow "grow"

def quoteUnfunded : Source := Id.run do
  let implementation := grow
  let instructions := implementation.instructions.extract 0 (implementation.instructions.size - 1) ++
    #[instruction "unfunded_difference" "Borrow proves the complete charge exceeds remaining gas"
      (.sub64 (word "gas") (word "expansion_cost") (some true))]
  return { implementation with
    name := "memory_quote_unfunded", instructions
    callable := some ⟨"memory_quote", rangeArguments⟩
    outputs := quoteOutputs (literal 0) (word "new_extent") (literal 1)
    returns := #[literal 0, word "new_extent", literal 1] }

private def reduceOr (registerPrefix : String) (values : Array Expr) : Array Instruction × Expr := Id.run do
  let mut result := values[0]?.getD (literal 0)
  let mut instructions := #[]
  for i in [1:values.size] do
    let next := values[i]?.getD (literal 0)
    let name := s!"{registerPrefix}_overlap_{i}"
    instructions := instructions.push (instruction name "Conjunction for exact word OR reduction" (.and64 result next))
    result := (result.xor next).xor (word name)
  return (instructions, result)

/-- Oversized nonempty ranges always fail. The legacy truncated extent is
retained as a quote result, never as permission to continue successfully. -/
def quoteGeometry : Source := Id.run do
  let geometry := #[(word "offset_0").xor (word "offset_low"), word "offset_1", word "offset_2", word "offset_3",
    (word "count_0").xor (word "count_low"), word "count_1", word "count_2", word "count_3",
    (word "required_extent").xor (word "truncated_extent")]
  let (countInstructions, countOr) := reduceOr "nonempty" (words "count")
  let (geometryInstructions, geometryOr) := reduceOr "geometry" geometry
  let resultExtent := (word "old_extent").xor (word "extent_correction")
  return {
    name := "memory_quote_geometry", inputs := rangeInputs
    instructions := #[
      instruction "offset_low" "Low 26 offset bits, used only for failed-quote compatibility" (.slice (word "offset_0") 0 26),
      instruction "count_low" "Low 26 count bits, used only for failed-quote compatibility" (.slice (word "count_0") 0 26),
      instruction "range_end" "Exact sum of the two truncated byte quantities" (.add64 (word "offset_low") (word "count_low") (some false)),
      instruction "rounded_end" "Rounded truncated byte end" (.add64 (word "range_end") (literal 31) (some false)),
      instruction "required_extent" "Complete 23-bit truncated geometric extent" (.slice (word "rounded_end") 5 59),
      instruction "truncated_extent" "Low 21 geometric bits, returned only with failed=1" (.slice (word "required_extent") 0 21)] ++
      countInstructions ++ #[instruction "count_is_zero" "Canonical empty-count flag" (.isZero64 countOr)] ++
      geometryInstructions ++ #[
        instruction "geometry_is_zero" "Canonical flag for safe geometry" (.isZero64 geometryOr),
        instruction "quote_grows" "Legacy geometric growth selector"
          (.lessThan #[word "old_extent"] #[word "required_extent"]),
        instruction "extent_correction" "Select the legacy failed-quote extent"
          (.fieldMul (word "quote_grows") ((word "old_extent").xor (word "truncated_extent")))]
    assertions := #[.range (word "gas") 32, .range (word "old_extent") 21,
      .equal (word "count_is_zero") (literal 0), .equal (word "geometry_is_zero") (literal 0)]
    outputs := quoteOutputs (literal 0) resultExtent (literal 1)
    sends := #[], receives := #[]
    callable := some ⟨"memory_quote", rangeArguments⟩
    returns := #[literal 0, resultExtent, literal 1] }

def components : Array Source :=
  #[admit, empty, within, grow, growOne, quoteEmpty, quoteWithin, quoteGrow, quoteUnfunded, quoteGeometry]

end ZkEvm.WordDsl.Memory
