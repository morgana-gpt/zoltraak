import ZkEvm.WordDsl.CallInputs
import ZkEvm.WordDsl.OpcodeSet

/-! Zero-explicit-value depth-limit outcome in the current ordinary,
nonempty, nonnative resolved domain. The actual cold depth is literal
1024; no independent depth advice or depth comparison is required. The
producer already reserved a zero result and cleared return data. This
source preserves that state and post-lookup gas, then resumes the cached
parent without creating a child. Only cached shared fault clears gas.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallDepthSoftFailure
open StackStep

private def recipientMetadata : Word256 :=
  ⟨word "recipient_nonce",word "recipient_code_owner",
    word "recipient_code_size_exists",word "recipient_persistent_epoch"⟩

private def resolved : CallProtocol.Resolved := {
  prepared := CallInputs.zeroValuePacket
  executedCodeOwner := word "executed_code_owner"
  executedCodeSize := word "executed_code_size"
  isNative := literal 0,emptyTouch := literal 0
  recipientMetadata }

def source : Except String Source := do
  let lookup ← OpcodeSet.fragment "soft_failure_opcode" (word "source_opcode") #[0xf1,0xf2,0xf4,0xfa]
  let dispatchResidue := (word "parent_dispatch").xor ((word "cached_parent_fault").scale 65536)
  let depth : Word256 := ⟨literal 1024,literal 0,literal 0,literal 0⟩
  return {
    name := "opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_depth_limit_soft_failure"
    inputs := CallInputs.zeroValueInputs ++ #[
      named "executed_code_owner" "Resolved ordinary immutable-code owner",
      named "executed_code_size" "Resolved positive semantic code length",
      named "recipient_nonce" "Original recipient account nonce",
      named "recipient_code_owner" "Original recipient immutable-code owner",
      named "recipient_code_size_exists" "Original recipient packed code size/existence",
      named "recipient_persistent_epoch" "Original recipient full persistent epoch",
      named "parent_depth_time" "Previous timestamp of the actual parent depth field"]
    instructions := lookup.instructions ++ #[
      instruction "nonempty_code" "This source keeps the current nonempty resolved scope explicit"
        (.sub64 (word "executed_code_size") (literal 1) (some false)),
      instruction "cached_parent_fault" "Canonical shared-fault bit of the actual cached dispatch"
        (.slice (word "parent_dispatch") 16 1),
      instruction "resumed_parent_hot" "Preserve packed parent hot; discard gas only for cached shared fault"
        (.and64 (word "parent_hot")
          ((literal (2 ^ 64 - 1)).xor ((word "cached_parent_fault").scale (2 ^ 32 - 1)))),
      instruction "parent_depth_order" "The actual depth-limit history read strictly advances its timestamp"
        (.sub64 (word "parent_depth_time") (word "clock") (some true)),
      instruction "clock_next" "Resume parent immediately after the soft-failure phase"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := lookup.assertions ++ #[
      .range dispatchResidue 8,
      .fieldMul (word "cached_parent_fault") dispatchResidue (literal 0)]
    outputs := #[]
    receives := #[resolved.message,
      memory 4 (word "parent_frame") (literal 0x104) (word "parent_depth_time") depth]
    sends := #[
      #[literal 2,word "parent_dispatch",word "run",word "clock_next",word "parent_frame",
        word "parent_code",word "parent_pc",word "resumed_parent_hot",word "parent_code_size"],
      memory 4 (word "parent_frame") (literal 0x104) (word "clock") depth] }

def components : Except String (Array Source) := do return #[← source]

end ZkEvm.WordDsl.CallDepthSoftFailure
