import ZkEvm.WordDsl

/-! Direct word-DSL source for nonempty, growing EVM memory ranges.
The successful path subtracts the complete expansion cost from remaining gas.
Empty ranges and ranges already within the paid extent use separate paths.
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
    outputs := #[
      ⟨"remaining_gas", "Remaining gas after expansion", word "gas_next"⟩,
      ⟨"paid_extent", "New paid extent in 32-byte words", word "new_extent"⟩]
    sends := #[], receives := #[]
    returns := #[word "gas_next", word "new_extent"] }

end ZkEvm.WordDsl.Memory
