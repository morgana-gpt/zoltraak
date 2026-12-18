import ZkEvm.WordDsl.StackStep

/-! CALL-family requested/forwarded gas in bounded word arithmetic.
The complete requested EVM word remains authenticated at its stack port.
Only its low 32 bits and an exact nonzero-upper-224-bit indicator need to
cross the later account-resolution/entry packets: every forwarding cap is
strictly below 2^32. A positive upper indicator therefore dominates the cap.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallGas
open StackStep

structure RequestView where
  instructions : Array Instruction
  value : Expr

/-- R = low32(requested) XOR (upper224_nonzero * 2^32).
For every cap < 2^32, min(requested,cap) = min(R,cap). The OR reduction and
zero test inspect every upper bit; no width annotation is trusted here.
-/
def requestView (registerPrefix : String) (requested : Word256) : RequestView := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let emit := fun suffix role operation => instruction s!"{registerPrefix}_{suffix}" role operation
  let mut instructions := #[emit "low" "Requested gas bits zero through 31"
    (.slice requested.limb0 0 32)]
  let mut upper := requested.limb0.xor (localWord "low")
  for limb in [1:4] do
    let next := requested.toArray[limb]?.getD (literal 0)
    instructions := instructions.push (emit s!"upper_overlap_{limb}"
      "Conjunction for the exact OR of all upper requested-gas bits" (.and64 upper next))
    upper := (upper.xor next).xor (localWord s!"upper_overlap_{limb}")
  instructions := instructions.push (emit "upper_zero"
    "Canonical flag that every one of the upper 224 requested-gas bits is zero"
    (.isZero64 upper))
  return {
    instructions := instructions
    value := (localWord "low").xor (((localWord "upper_zero").xor (literal 1)).scale (2 ^ 32)) }

structure Forwarding where
  instructions : Array Instruction
  assertions : Array Assertion
  cap : Expr
  forwarded : Expr
  retained : Expr
  childGas : Expr

/-- Given remaining gas below 2^32 and a canonical value-present flag,
forward min(requestedView, gas-floor(gas/64)), add the 2300 stipend only
to child gas, and retain gas-forwarded in the parent. Child gas must still
fit 32 bits. The source caller binds valuePresent to its actual EVM amount;
this helper does not infer that flag from unrelated physical inputs.
-/
def forwarding (registerPrefix : String) (available requestedView valuePresent : Expr) : Forwarding := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let emit := fun suffix role operation => instruction s!"{registerPrefix}_{suffix}" role operation
  let cap := localWord "cap"
  let forwarded := cap.xor (localWord "selected_difference")
  let knownZero := valuePresent.terms.isEmpty && valuePresent.constant == 0
  let knownOne := valuePresent.terms.isEmpty && valuePresent.constant == 1
  let mut instructions := #[
    emit "available_low" "Low six available-gas bits for exact division by 64"
      (.slice available 0 6),
    emit "cap" "EIP-150 cap: available gas minus its floor division by 64"
      (.sub64 available ((available.xor (localWord "available_low")).scale
        (inverseBasisPower 6)) (some false)),
    emit "request_is_smaller" "Canonical unsigned requested-view/cap comparison"
      (.lessThan #[requestedView] #[cap]),
    emit "selected_difference" "Select the smaller bounded forwarding amount"
      (.fieldMul (localWord "request_is_smaller") (requestedView.xor cap)),
    emit "retained" "Parent gas after subtracting only the forwarded amount"
      (.sub64 available forwarded (some false))]
  let mut assertions := #[Assertion.range available 32]
  let mut childGas := forwarded
  -- With public zero stipend, the exact comparison/selection already gives
  -- childGas <= cap <= available < 2^32. Keep this result as an affine view.
  if !knownZero then
    instructions := instructions.push (emit "child_gas"
      "Forwarded gas plus the value stipend; result must fit 32 bits"
      (.add64 forwarded (valuePresent.scale 2300) (some false)))
    childGas := localWord "child_gas"
    assertions := assertions.push (.range childGas 32)
    if !knownOne then assertions := assertions.push (.range valuePresent 1)
  return {
    instructions, assertions, cap, forwarded, retained := localWord "retained", childGas }

end ZkEvm.WordDsl.CallGas
