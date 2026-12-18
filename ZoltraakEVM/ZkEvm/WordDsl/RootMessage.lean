import ZkEvm.WordDsl.RootProtocol

/-! Three direct root-message completion bodies.
The owned lease issuer, irreversible accounting and cleanup completion are
missing producers; this family does not replace them with private calls.
Only a conditional lease boundary is admitted at the current checkpoint.
Private pending 115 and rollback 9/8 endpoints must not be external.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.RootMessage
open StackStep RootProtocol

private def root : TransactionRoot := {
  run := word "run", transactionScope := word "transaction_scope",
  rootFrame := word "root_frame", transactionStartClock := word "transaction_start_clock",
  transactionFinalClock := word "transaction_final_clock", blockFinalClock := word "block_final_clock" }

private def lease : RootLease := ⟨root, word "rollback_mark"⟩

private def returnedRam : ReturnedRam :=
  ⟨word "return_owner", word "return_offset", word "return_length"⟩

private def rootInputs : Array NamedWord := #[
  named "run" "Combined block execution and journal owner",
  named "transaction_scope" "Fresh transaction scope below 2^31, independent of persistent epoch",
  named "root_frame" "Fresh frame whose actual launch owns the root lease",
  named "transaction_start_clock" "Authorized clock before stateful transaction preparation",
  named "transaction_final_clock" "Upper bound on this transaction's rollback, accounting and cleanup",
  named "block_final_clock" "Upper bound on the combined execution"]

private def returnInputs : Array NamedWord := #[
  named "remaining_gas" "Unused message gas from the actual halt",
  named "return_owner" "Immutable RAM owner from the actual halt",
  named "return_offset" "Byte offset from the actual halt",
  named "return_length" "Byte length from the actual halt"]

private def halt (status : Expr) : Array Expr :=
  FrameProtocol.halt root.run root.rootFrame (word "halt_clock") status
    (word "remaining_gas") returnedRam.owner returnedRam.offset returnedRam.length

private def outcome (clock status rawRefund retainedTop : Expr) : Array Expr :=
  RootMessageOutcome.packet {
    root, clock, status, remainingGas := word "remaining_gas", returnedRam, rawRefund, retainedTop }

private def pending : Array Expr :=
  RootFailurePending.packet {
    root, status := word "status", remainingGas := word "remaining_gas",
    returnedRam, rollbackMark := word "rollback_mark" }

private def joinInputs : Array NamedWord :=
  rootInputs ++ #[
    named "rollback_mark" "Actual journal top captured by the leased root launch",
    named "halt_clock" "Clock of the actual root-message halt",
    named "previous_frontier" "Actual owned journal-head timestamp",
    named "trail_top" "Actual owned journal top at the root halt"] ++ returnInputs

private def clockInstructions (completionClock : Expr) : Array Instruction := #[
  instruction "transaction_start_positive" "The authorized transaction-start clock is positive"
    (.sub64 root.transactionStartClock (literal 1) (some false)),
  instruction "halt_after_start" "Root halt is not before the authorized transaction start"
    (.sub64 (word "halt_clock") root.transactionStartClock (some false)),
  instruction "completion_before_limit" "Message completion does not exceed the transaction clock bound"
    (.sub64 root.transactionFinalClock completionClock (some false)),
  instruction "transaction_before_block_limit" "Transaction clock bound does not exceed the block bound"
    (.sub64 root.blockFinalClock root.transactionFinalClock (some false)),
  instruction "frontier_before_halt" "Actual journal frontier does not follow the root halt"
    (.sub64 (word "halt_clock") (word "previous_frontier") (some false)),
  instruction "top_above_mark" "The retained committed prefix is not below the leased root mark"
    (.sub64 (word "trail_top") (word "rollback_mark") (some false))]

def success : Source := {
  name := "root_message_success"
  inputs := joinInputs ++ #[
    named "raw_refund" "Actual signed 64-bit root-frame message refund delta",
    named "refund_time" "Previous timestamp of the real root refund field"]
  instructions := #[
    instruction "completion_clock" "First message-completion clock after the refund read; no wrap"
      (.add64 (word "halt_clock") (literal 1) (some false)),
    instruction "refund_before_halt" "The actual refund timestamp is strictly earlier than the halt"
      (.sub64 (word "refund_time") (word "halt_clock") (some true))] ++
    clockInstructions (word "completion_clock")
  assertions := #[.range root.transactionScope 31]
  outputs := #[]
  receives := #[lease.packet, halt (literal 0),
    JournalProtocol.head root.run (word "previous_frontier") (word "trail_top"),
    memory 4 root.rootFrame (literal 0x103) (word "refund_time")
      ⟨word "raw_refund", literal 0, literal 0, literal 0⟩]
  sends := #[
    memory 4 root.rootFrame (literal 0x103) (word "halt_clock")
      ⟨word "raw_refund", literal 0, literal 0, literal 0⟩,
    outcome (word "completion_clock") (literal 0) (word "raw_refund") (word "trail_top")] }

def failureBegin : Source := {
  name := "root_message_failure_begin"
  inputs := joinInputs ++ #[named "status" "Actual halt status, exactly REVERT 1 or exceptional failure 2"]
  instructions := clockInstructions (word "halt_clock")
  assertions := #[.range root.transactionScope 31,
    .fieldMul ((word "status").xor (literal 1)) ((word "status").xor (literal 2)) (literal 0)]
  outputs := #[]
  receives := #[lease.packet, halt (word "status"),
    JournalProtocol.head root.run (word "previous_frontier") (word "trail_top")]
  sends := #[pending,
    JournalProtocol.cursor root.run (word "halt_clock") (word "trail_top")
      (word "rollback_mark") root.rootFrame] }

def afterRollback : Source := {
  name := "root_message_after_rollback"
  inputs := rootInputs ++ returnInputs ++ #[
    named "rollback_mark" "The exact mark carried by the private failure continuation",
    named "status" "Failure status carried by the private continuation",
    named "rollback_clock" "Clock of the actual matching rollback completion"]
  instructions := #[
    instruction "rollback_after_start" "Rollback completion is not before transaction start"
      (.sub64 (word "rollback_clock") root.transactionStartClock (some false)),
    instruction "rollback_before_limit" "Actual rollback completion stays within this transaction"
      (.sub64 root.transactionFinalClock (word "rollback_clock") (some false))]
  assertions := #[]
  outputs := #[]
  receives := #[pending,
    JournalProtocol.completion root.run root.rootFrame (word "rollback_clock") (word "rollback_mark")]
  sends := #[outcome (word "rollback_clock") (word "status") (literal 0) (word "rollback_mark")] }

def components : Array Source := #[success, failureBegin, afterRollback]

end ZkEvm.WordDsl.RootMessage
