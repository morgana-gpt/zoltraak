import ZkEvm.WordDsl.StackStep

/-! Exact ordinary integer multiplication of gas by a full EVM price.

The five output limbs retain the complete product, including its bits above
255. This pure callable does not purchase gas, compare balances or mutate
state. It uses radix 2^21, shared Narrow21 products and checked integer sums.
Every affine shift below has constrained support ending before bit 64, so no
polynomial-field reduction is interpreted as an ordinary integer shift.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.GasPriceProduct
open StackStep

def inputs : Array NamedWord :=
  #[named "gas" "Complete unsigned gas amount; explicitly constrained to 32 bits"] ++
  limbInputs "price" "Full unsigned 256-bit integer price, in little-endian 64-bit limbs"

def arguments : Array Expr := inputs.map (fun input => word input.name)

def source : Source := Id.run do
  let mut instructions : Array Instruction := #[]
  let mut priceDigits : Array Expr := #[]
  -- Twelve full radix digits and the actual four high price bits.
  for index in [:13] do
    let first := 21 * index
    let limb := first / 64
    let offset := first % 64
    let width := min 21 (256 - first)
    if offset + width ≤ 64 then
      instructions := instructions.push (instruction s!"price_digit_{index}"
        s!"Price bits {first} through {first + width - 1}; complete radix digit"
        (.slice (word s!"price_{limb}") offset width))
      priceDigits := priceDigits.push (word s!"price_digit_{index}")
    else
      let lowWidth := 64 - offset
      instructions := instructions ++ #[
        instruction s!"price_digit_{index}_low"
          s!"Low {lowWidth} bits of the radix digit crossing a physical price limb"
          (.slice (word s!"price_{limb}") offset lowWidth),
        instruction s!"price_digit_{index}_high"
          s!"Remaining {width - lowWidth} bits from the next physical price limb"
          (.slice (word s!"price_{limb + 1}") 0 (width - lowWidth))]
      -- Both constrained fragments occupy disjoint bits below bit 21.
      priceDigits := priceDigits.push ((word s!"price_digit_{index}_low").xor
        ((word s!"price_digit_{index}_high").scale (2 ^ lowWidth)))
  instructions := instructions ++ #[
    instruction "gas_digit_0" "Low 21 bits of the explicitly bounded gas amount"
      (.slice (word "gas") 0 21),
    instruction "gas_digit_1" "High 11 bits of the explicitly bounded gas amount"
      (.slice (word "gas") 21 11)]
  for priceIndex in [:13] do
    for gasIndex in [:2] do
      instructions := instructions.push (instruction s!"product_{priceIndex}_{gasIndex}"
        s!"Exact radix product of price digit {priceIndex} and gas digit {gasIndex}; at most 42 bits"
        (.narrowMul21 (priceDigits[priceIndex]?.getD (literal 0)) (word s!"gas_digit_{gasIndex}")))
  let mut digits : Array Expr := #[]
  let mut finalColumn := literal 0
  for index in [:14] do
    let mut total := word "product_0_0"
    if index = 13 then
      instructions := instructions.push (instruction "column_sum_13"
        "Complete final column: top product plus the preceding complete carry"
        (.add64 (word "product_12_1") (word "column_carry_12") (some false)))
      total := word "column_sum_13"
    else if index > 0 then
      instructions := instructions ++ #[
        instruction s!"column_products_{index}"
          "Complete sum of both contributing products, without unsigned overflow"
          (.add64 (word s!"product_{index}_0") (word s!"product_{index - 1}_1") (some false)),
        instruction s!"column_sum_{index}"
          "Complete column plus its incoming radix carry, without unsigned overflow"
          (.add64 (word s!"column_products_{index}") (word s!"column_carry_{index - 1}") (some false))]
      total := word s!"column_sum_{index}"
    if index < 13 then
      instructions := instructions ++ #[
        instruction s!"column_digit_{index}"
          "Low 21 bits of the complete column, retained as the actual product digit"
          (.slice total 0 21),
        instruction s!"column_carry_{index}"
          "All 43 remaining high bits, not a guessed or prematurely narrowed carry"
          (.slice total 21 43)]
      digits := digits.push (word s!"column_digit_{index}")
    else
      finalColumn := total
      digits := digits.push total
  -- Four radix digits cross output-word boundaries. Split both fragments so
  -- every later coefficient shift has actual constrained support below 64.
  for boundary in [:4] do
    let digitIndex := 3 * (boundary + 1)
    let lowWidth := boundary + 1
    instructions := instructions ++ #[
      instruction s!"boundary_{boundary}_low"
        s!"First {lowWidth} bits of the radix digit crossing output boundary {boundary}"
        (.slice (digits[digitIndex]?.getD (literal 0)) 0 lowWidth),
      instruction s!"boundary_{boundary}_high"
        s!"Remaining {21 - lowWidth} bits after output boundary {boundary}"
        (.slice (digits[digitIndex]?.getD (literal 0)) lowWidth (21 - lowWidth))]
  let mut result : Array Expr := #[]
  for index in [:4] do
    let mut value := if index = 0 then digits[0]?.getD (literal 0)
      else word s!"boundary_{index - 1}_high"
    let firstDigit := 3 * index + 1
    let firstShift := if index = 0 then 21 else 21 - index
    value := value.xor ((digits[firstDigit]?.getD (literal 0)).scale (2 ^ firstShift))
    value := value.xor ((digits[firstDigit + 1]?.getD (literal 0)).scale (2 ^ (firstShift + 21)))
    value := value.xor ((word s!"boundary_{index}_low").scale (2 ^ (63 - index)))
    result := result.push value
  result := result.push ((word "boundary_3_high").xor
    ((digits[13]?.getD (literal 0)).scale (2 ^ 17)))
  return {
    name := "helper_gas_u32_price_u256_product"
    inputs, instructions
    assertions := #[.range (word "gas") 32, .range finalColumn 15]
    outputs := result.mapIdx (fun index value =>
      ⟨s!"product_limb_{index}", s!"Complete integer product limb {index}; little-endian, with all high product bits retained", value⟩)
    receives := #[], sends := #[], calls := #[]
    callable := some ⟨"gas_price_product", arguments⟩
    returns := result }

def components : Array Source := #[source]

end ZkEvm.WordDsl.GasPriceProduct
