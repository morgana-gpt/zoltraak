import ZkEvm.WordDsl.StackStep

/-! Exact original/current/new SSTORE pricing and signed refund delta.
All EVM words have four explicit limbs. Exact OR reductions avoid treating
a cancelling XOR or a field fingerprint as a 256-bit equality test.
The helper is a real callable component with argument/result receipts.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StoragePricing
open StackStep

private def zeroTest (flagName : String) (value : Word256) : Array Instruction := Id.run do
  let low := (value.limb0.xor value.limb1).xor (word s!"{flagName}_overlap_low")
  let high := (value.limb2.xor value.limb3).xor (word s!"{flagName}_overlap_high")
  return #[
    instruction s!"{flagName}_overlap_low" "Conjunction for the exact low-pair OR"
      (.and64 value.limb0 value.limb1),
    instruction s!"{flagName}_overlap_high" "Conjunction for the exact high-pair OR"
      (.and64 value.limb2 value.limb3),
    instruction s!"{flagName}_overlap_pairs" "Conjunction of the two pairwise OR views" (.and64 low high),
    instruction flagName "Canonical flag: all four source limbs are zero"
      (.isZero64 ((low.xor high).xor (word s!"{flagName}_overlap_pairs")))]

def source : Source := Id.run do
  let original := Word256.ofPrefix "original"
  let current := Word256.ofPrefix "current"
  let next := Word256.ofPrefix "next"
  let same := word "current_equals_next"
  let clean := word "original_equals_current"
  let originalZero := word "original_is_zero"
  let currentZero := word "current_is_zero"
  let nextZero := word "next_is_zero"
  let reset := word "original_equals_next"
  let cleanCharge := (literal 2900).xor (originalZero.scale (Nat.xor 2900 20000))
  let resetRefund := (literal 2800).xor (originalZero.scale (Nat.xor 2800 19900))
  let warmCharge := (literal 100).xor (word "warm_charge_difference")
  let cleanRefund := (word "add_clear").scale 4800
  let instructions :=
    zeroTest "current_equals_next" (current.zipWith next Expr.xor) ++
    zeroTest "original_equals_current" (original.zipWith current Expr.xor) ++
    zeroTest "original_is_zero" original ++ zeroTest "current_is_zero" current ++
    zeroTest "next_is_zero" next ++
    zeroTest "original_equals_next" (original.zipWith next Expr.xor) ++ #[
      instruction "clean_change" "A changed value whose current value equals the original"
        (.fieldMul ((literal 1).xor same) clean),
      instruction "warm_charge_difference" "Select the clean-change charge instead of 100"
        (.fieldMul (word "clean_change") (cleanCharge.xor (literal 100))),
      instruction "charge" "Complete warm charge plus the cold surcharge"
        (.add64 warmCharge (((literal 1).xor (word "slot_warm")).scale 2100) (some false)),
      instruction "remove_clear" "A previously nonzero slot whose current value is zero"
        (.fieldMul ((literal 1).xor originalZero) currentZero),
      instruction "add_clear" "A previously nonzero slot whose new value is zero"
        (.fieldMul ((literal 1).xor originalZero) nextZero),
      instruction "reset_refund" "Refund for restoring the original value"
        (.fieldMul reset resetRefund),
      instruction "positive_refund" "Clear and reset contributions before any removed refund"
        (.add64 cleanRefund (word "reset_refund") (some false)),
      instruction "dirty_refund" "Signed dirty-slot delta in 64-bit two's complement"
        (.sub64 (word "positive_refund") ((word "remove_clear").scale 4800) none),
      instruction "clean_refund_difference" "Select the clean-slot refund instead of the dirty delta"
        (.fieldMul clean (cleanRefund.xor (word "dirty_refund"))),
      instruction "refund_delta" "Unchanged slots have zero refund delta"
        (.fieldMul ((literal 1).xor same)
          ((word "dirty_refund").xor (word "clean_refund_difference")))]
  return {
    name := "helper_SSTORE_0x55_pricing"
    inputs := limbInputs "original" "Transaction-original storage value" ++
      limbInputs "current" "Current persistent storage value" ++
      limbInputs "next" "Requested new persistent storage value" ++
      #[named "slot_warm" "Canonical slot-warmth flag"]
    instructions
    assertions := #[.range (word "slot_warm") 1]
    receives := #[]
    sends := #[]
    outputs := #[⟨"charge", "Complete gas charge including cold surcharge", word "charge"⟩,
      ⟨"refund_delta", "Signed 64-bit two's-complement refund delta", word "refund_delta"⟩,
      ⟨"unchanged", "Canonical current-equals-new flag", same⟩]
    callable := some ⟨"sstore_pricing", original.toArray ++ current.toArray ++ next.toArray ++ #[word "slot_warm"]⟩
    returns := #[word "charge", word "refund_delta", same] }

end ZkEvm.WordDsl.StoragePricing
