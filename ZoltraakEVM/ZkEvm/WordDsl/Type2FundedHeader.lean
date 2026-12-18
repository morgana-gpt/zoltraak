import ZkEvm.WordDsl.Type2AccessCounted
import ZkEvm.WordDsl.FeeAffordability

/-! Actual byte-bound type-2 header arithmetic against a conditional balance.

Extend the existing source directly so its private actual gas, maximum fee,
value and checked effective price feed the funding receipt. No field is
decoded twice, and no price/product becomes a new logical argument. Balance
remains explicit caller context; this source does not authenticate or write
an account, recover a sender, or issue transaction authority.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Type2FundedHeader
open StackStep

def arguments : Array Expr := Type2AccessCounted.arguments ++ (Word256.ofPrefix "balance").toArray

def source : Source := Id.run do
  let previous := Type2AccessCounted.source
  let funding := FeeAffordability.source
  let fundingResults := funding.outputs.map (fun output => word s!"funding_{output.name}")
  let checkedPrice := (Array.range 4).map (fun index => word s!"checked_effective_price_{index}")
  return { previous with
    name := "helper_type2_funded_header"
    inputs := previous.inputs ++
      limbInputs "balance" "Explicit conditional account-balance context; this source does not authenticate state" ++
      funding.outputs.map (fun output =>
        named s!"funding_{output.name}" s!"Bound conditional-balance arithmetic return: {output.role}")
    outputs := previous.outputs ++ funding.outputs.map (fun output =>
      ⟨output.name, output.role, word s!"funding_{output.name}"⟩)
    callable := some ⟨"type2_funded_header", arguments⟩
    returns := previous.returns ++ fundingResults
    calls := previous.calls.push
      ⟨"transaction_fee_affordability_debit", #[word "gas_limit"] ++
        (Word256.ofPrefix "fee_cap").toArray ++ checkedPrice ++
        (Word256.ofPrefix "decoded_value").toArray ++ (Word256.ofPrefix "balance").toArray,
        fundingResults⟩ }

def components : Array Source := #[source]

end ZkEvm.WordDsl.Type2FundedHeader
