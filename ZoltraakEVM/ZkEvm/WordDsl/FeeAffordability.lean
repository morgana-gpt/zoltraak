import ZkEvm.WordDsl.GasPriceProduct

/-! Pure full-width affordability and gas-debit arithmetic.

Both five-limb costs are actual gas_price_product receipt results. Funding
covers gas times maximum price plus message value in five complete limbs;
the debit subtracts only gas times effective price. No account history,
transaction authority or state mutation is introduced by this arithmetic.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.FeeAffordability
open StackStep

def logicalInputs : Array NamedWord :=
  #[named "gas" "Complete gas amount; the actual product receipts constrain its 32-bit width"] ++
  limbInputs "max_fee" "Complete unsigned maximum fee per gas" ++
  limbInputs "effective_price" "Complete unsigned effective price per gas" ++
  limbInputs "message_value" "Message value reserved by the funding check; not debited here" ++
  limbInputs "balance" "Explicit unsigned sender balance supplied to this pure arithmetic caller"

def arguments : Array Expr := logicalInputs.map (fun input => word input.name)

private def fiveWords (registerPrefix : String) : Array Expr :=
  (Array.range 5).map (fun index => word s!"{registerPrefix}_{index}")

def source : Source := Id.run do
  let maxFee := (Word256.ofPrefix "max_fee").toArray
  let effectivePrice := (Word256.ofPrefix "effective_price").toArray
  let messageValue := (Word256.ofPrefix "message_value").toArray
  let balance := (Word256.ofPrefix "balance").toArray
  let maxCost := fiveWords "max_cost"
  let paidCost := fiveWords "paid_cost"
  let requiredCost := fiveWords "required_cost"
  let remaining := (Word256.ofPrefix "balance_next").toArray
  let costAdvice := (Array.range 5).flatMap (fun index => #[
    named s!"max_cost_{index}" s!"Bound complete G times maximum-fee receipt limb {index}",
    named s!"paid_cost_{index}" s!"Bound complete G times effective-price receipt limb {index}"])
  return {
    name := "helper_transaction_fee_affordability_debit"
    inputs := logicalInputs ++ costAdvice
    instructions := #[
      instruction "effective_exceeds_maximum" "Full unsigned effective-price comparison, including every high limb"
        (.lessThan maxFee effectivePrice),
      ⟨(Array.range 5).map (fun index =>
          named s!"required_cost_{index}" s!"Complete five-limb maximum gas cost plus message value, limb {index}"),
        .addChain maxCost (messageValue.push (literal 0)) false⟩,
      instruction "unfunded" "Compare all five required-cost limbs against the balance padded with high zero"
        (.lessThan (balance.push (literal 0)) requiredCost),
      ⟨limbInputs "balance_next" "Exact balance after debiting only the actual effective gas charge",
        .addChain balance (paidCost.extract 0 4) true⟩]
    assertions := #[
      .equal (word "effective_exceeds_maximum") (literal 0),
      .equal (word "unfunded") (literal 0),
      .equal (word "paid_cost_4") (literal 0)]
    outputs := paidCost.mapIdx (fun index value =>
      ⟨s!"upfront_charge_limb_{index}", "Complete effective gas charge; the fifth limb is explicitly checked zero", value⟩) ++
      remaining.mapIdx (fun index value =>
        ⟨s!"remaining_balance_limb_{index}", "Balance after the gas charge; message value has not been debited", value⟩)
    receives := #[], sends := #[]
    callable := some ⟨"transaction_fee_affordability_debit", arguments⟩
    returns := paidCost ++ remaining
    calls := #[
      ⟨"gas_price_product", #[word "gas"] ++ maxFee, maxCost⟩,
      ⟨"gas_price_product", #[word "gas"] ++ effectivePrice, paidCost⟩] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.FeeAffordability
