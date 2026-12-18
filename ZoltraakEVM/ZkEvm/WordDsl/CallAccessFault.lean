import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.FrameProtocol

/-! Insufficient account-access gas after successful zero-value preparation.
The actual warmth history determines the warm/cold price, but its payload
is preserved. No account metadata/code read, warming append, allocation or
journal effect precedes the exceptional halt. The read strictly advances
its timestamp, so it cannot cancel as a free history self-loop.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallAccessFault
open StackStep

private def price : Expr :=
  (literal 100).xor (((word "was_warm").xor (literal 1)).scale (Nat.xor 100 2600))

def source : Source := {
  name := "call_resolve_zero_value_account_access_gas_fault"
  inputs := CallInputs.zeroValueInputs ++ #[
    named "was_warm" "Actual canonical target warmth in this transaction scope",
    named "warm_time" "Previous timestamp of the actual target account-warmth history"]
  instructions := #[
    instruction "remaining_gas" "Actual gas after immediate preparation memory charges"
      (.slice (word "parent_hot") 0 32),
    instruction "transaction_scope" "Exact transaction-local scope from the admitted packed context"
      (.slice StorageContext.payload.limb2 33 31),
    instruction "insufficient_gas" "Borrow proves gas is below the actual 100/2600 account-access charge"
      (.sub64 (word "remaining_gas") price (some true)),
    instruction "warm_order" "The warmth read strictly advances its actual prior timestamp"
      (.sub64 (word "warm_time") (word "clock") (some true)),
    instruction "clock_next" "Exceptional halt follows the failed account-access charge"
      (.add64 (word "clock") (literal 1) (some false))]
  assertions := #[.range (word "was_warm") 1]
  outputs := #[]
  receives := #[CallInputs.zeroValuePacket.message,
    AccountProtocol.warmth CallInputs.target (word "transaction_scope") (word "warm_time") (word "was_warm")]
  sends := #[
    FrameProtocol.halt (word "run") (word "parent_frame") (word "clock_next")
      (literal 2) (literal 0) (literal 0) (literal 0) (literal 0),
    AccountProtocol.warmth CallInputs.target (word "transaction_scope") (word "clock") (word "was_warm")] }

def components : Array Source := #[source]

end ZkEvm.WordDsl.CallAccessFault
