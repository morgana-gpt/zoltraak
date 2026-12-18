import ZkEvm.WordDsl.FrameProtocol
import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.JournalProtocol

/-! Shared CALL-family return consumers.
Saved child fields have one canonical producer/consumer ABI:
0x110 = [parent frame, code owner, code size, parent PC];
0x111 = [packed parent hot, parent dispatch, 0, 0];
0x112 = [output offset, output capacity, rollback mark, 0].
The three saved cells share one prior timestamp. Call-entry producers must
write exactly this layout; no legacy gas/height/extent fallback is accepted.
Return starts a shared copy job; failure first transfers journal-head
ownership to rollback. Copy completion alone restores parent execution.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.FrameReturn
open StackStep

structure ParentResumption where
  run : Expr
  childFrame : Expr
  ticket : Expr
  dispatch : Expr
  parentFrame : Expr
  code : Expr
  pc : Expr
  hot : Expr
  codeSize : Expr
  returnOwner : Expr
  returnOffset : Expr
  copySize : Expr
  outputOffset : Expr

def ParentResumption.copyCursor (parent : ParentResumption) (clock : Expr) : Array Expr :=
  CopyProtocol.sliceCursor parent.run parent.ticket clock (literal 0)
    parent.returnOwner parent.returnOffset parent.parentFrame parent.outputOffset
    parent.copySize parent.copySize (literal 0)

def ParentResumption.savedControl (parent : ParentResumption) : Array Expr :=
  CopyProtocol.savedControl parent.run parent.ticket parent.dispatch parent.parentFrame
    parent.code parent.pc parent.hot parent.codeSize

def ParentResumption.rollbackPending (parent : ParentResumption) (mark : Expr) : Array Expr :=
  #[literal 26,parent.run,parent.childFrame,parent.ticket,parent.dispatch,parent.parentFrame,
    parent.code,parent.pc,parent.hot,parent.codeSize,parent.returnOwner,parent.returnOffset,
    parent.copySize,parent.outputOffset,mark]

private def resumptionInputs : Array NamedWord := #[
  named "run" "Execution identifier",
  named "child_frame" "Child frame whose return is being processed",
  named "ticket" "Halt timestamp and unique whole-copy ticket",
  named "parent_dispatch" "Parent successor opcode byte or exactly shared fault 65536",
  named "parent_frame" "Suspended parent frame",
  named "parent_code" "Suspended parent code owner",
  named "parent_pc" "Suspended parent successor PC",
  named "resumed_hot" "Parent packed hot after gas return and any dispatch-fault zeroing",
  named "parent_code_size" "Suspended parent code size",
  named "return_owner" "Immutable returned RAM slice owner",
  named "return_offset" "Immutable returned RAM byte offset",
  named "copy_size" "Returned bytes copied into the parent output range",
  named "output_offset" "Parent output-range byte offset"]

private def resumption (hot copySize : Expr) : ParentResumption := {
  run := word "run",childFrame := word "child_frame",ticket := word "clock",
  dispatch := word "parent_dispatch",parentFrame := word "parent_frame",code := word "parent_code",
  pc := word "parent_pc",hot,codeSize := word "parent_code_size",returnOwner := word "return_owner",
  returnOffset := word "return_offset",copySize,outputOffset := word "output_offset" }

private def savedCells : Array Word256 := #[
  ⟨word "parent_frame",word "parent_code",word "parent_code_size",word "parent_pc"⟩,
  ⟨word "parent_hot",word "parent_dispatch",literal 0,literal 0⟩,
  ⟨word "output_offset",word "output_capacity",word "rollback_mark",literal 0⟩]

private def startInputs (success : Bool) : Array NamedWord := #[
  named "run" "Execution identifier",named "child_frame" "Terminated child frame",
  named "clock" "Authenticated child-halt timestamp",
  named "child_gas" "Returned child gas, at most 32 bits",
  named "return_owner" "Immutable child return-data RAM owner",
  named "return_offset" "Immutable child return-data byte offset",
  named "return_length" "Immutable child return-data byte length"] ++
  (if success then #[] else #[named "status" "Child status: REVERT 1 or exceptional failure 2"]) ++ #[
    named "parent_frame" "Saved parent frame identifier",
    named "parent_code" "Saved parent immutable-code owner",
    named "parent_code_size" "Saved parent semantic code size",
    named "parent_pc" "Saved parent successor PC",
    named "parent_hot" "Saved packed remaining gas (32), height (11), paid extent (21 bits)",
    named "parent_dispatch" "Saved parent successor opcode byte or shared fault 65536",
    named "output_offset" "Saved parent output-range byte offset",
    named "output_capacity" "Saved parent output-range byte capacity",
    named "rollback_mark" "Saved journal head at child entry",
    named "result_time" "Previous parent reserved-result-cell timestamp",
    named "descriptor_time" "Previous parent return-descriptor timestamp",
    named "size_time" "Previous parent return-size timestamp",
    named "saved_time" "Common timestamp of the child's saved parent cells"] ++
  limbInputs "old_result" "Old parent reserved result cell" ++
  limbInputs "old_descriptor" "Old parent return-data descriptor" ++
  limbInputs "old_size" "Old parent return-data size field" ++
  (if success then #[
    named "child_refund" "Child signed refund counter",
    named "parent_refund" "Parent signed refund counter",
    named "child_refund_time" "Previous child-refund timestamp",
    named "parent_refund_time" "Previous parent-refund timestamp"] else #[
    named "trail_top" "Owned journal head before child rollback",
    named "previous_frontier" "Authenticated prior journal-head frontier"])

def start (success : Bool) : Except String Source := do
  let failedStatus ← if success then pure (none : Option OpcodeSet.Fragment) else do
    pure (some (← OpcodeSet.fragment "halt_status" (word "status") #[1,2]))
  let exception := match failedStatus with
    | none => literal 0 | some lookup => lookup.selector 2
  let dispatchResidue := (word "parent_dispatch").xor ((word "dispatch_fault").scale 65536)
  let copySize := (word "output_capacity").xor (word "copy_size_difference")
  let resumedHot := word "resumed_hot_value"
  let parent := resumption resumedHot copySize
  let addCarries := ((word "parent_hot").xor (word "child_gas")).xor (word "hot_with_returned_gas")
  let mut instructions := (match failedStatus with | none => #[] | some lookup => lookup.instructions) ++ #[
    instruction "clock_next" "First timestamp after the child halt; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "frame_difference" "Child frame and saved parent frame are distinct"
      (.sub64 ((word "child_frame").xor (word "parent_frame")) (literal 1) (some false)),
    instruction "parent_height" "Reserved-result height from the packed parent hot word"
      (.slice (word "parent_hot") 32 11),
    instruction "result_index" "Parent reserved result cell; empty height is forbidden"
      (.sub64 (word "parent_height") (literal 1) (some false)),
    instruction "hot_with_returned_gas" "Add child gas directly into packed parent hot"
      (.add64 (word "parent_hot") (word "child_gas") (some false)),
    instruction "dispatch_fault" "Canonical shared-fault bit of saved dispatch"
      (.slice (word "parent_dispatch") 16 1),
    instruction "resumed_hot_value" "Keep packed height/extent and clear gas only for shared fault"
      (.and64 (word "hot_with_returned_gas")
        ((literal (2 ^ 64 - 1)).xor ((word "dispatch_fault").scale (2 ^ 32 - 1)))),
    instruction "empty_return" "Canonical zero-return-length flag"
      (.isZero64 (word "return_length")),
    instruction "return_is_shorter" "Canonical return length/output capacity comparison"
      (.lessThan #[word "return_length"] #[word "output_capacity"]),
    instruction "copy_size_difference" "Choose the smaller return length/output capacity"
      (.fieldMul (word "return_is_shorter") ((word "return_length").xor (word "output_capacity")))]
  for field in #["result","descriptor","size","saved"] do
    instructions := instructions.push (instruction s!"{field}_difference"
      s!"Previous {field} timestamp must be strictly earlier than the halt"
      (.sub64 (word s!"{field}_time") (word "clock") (some true)))
  let mut assertions := (match failedStatus with | none => #[] | some lookup => lookup.assertions) ++ #[
    Assertion.range (word "child_gas") 32,
    Assertion.range (word "result_index") 10,
    Assertion.and64 addCarries (literal (2 ^ 32)) (literal 0),
    Assertion.range dispatchResidue 8,
    Assertion.fieldMul (word "dispatch_fault") dispatchResidue (literal 0),
    Assertion.range (word "return_offset") 26,Assertion.range (word "return_length") 26,
    Assertion.range (word "output_offset") 26,Assertion.range (word "output_capacity") 26,
    Assertion.fieldMul (word "empty_return") (word "return_owner") (literal 0),
    Assertion.fieldMul (word "empty_return") (word "return_offset") (literal 0),
    Assertion.fieldMul ((word "empty_return").xor (literal 1))
      ((word "return_owner").xor (word "child_frame")) (literal 0)]
  if success then
    instructions := instructions ++ #[
      instruction "refund_sum" "Signed refund sum before overflow validation"
        (.add64 (word "child_refund") (word "parent_refund") none),
      instruction "child_refund_sign" "Child refund sign bit" (.slice (word "child_refund") 63 1),
      instruction "parent_refund_sign" "Parent refund sign bit" (.slice (word "parent_refund") 63 1),
      instruction "refund_sum_sign" "Refund result sign bit" (.slice (word "refund_sum") 63 1),
      instruction "child_refund_difference" "Previous child-refund timestamp is strictly earlier"
        (.sub64 (word "child_refund_time") (word "clock") (some true)),
      instruction "parent_refund_difference" "Previous parent-refund timestamp is strictly earlier"
        (.sub64 (word "parent_refund_time") (word "clock") (some true))]
    let sameSign := (literal 1).xor ((word "child_refund_sign").xor (word "parent_refund_sign"))
    let changedSign := (word "refund_sum_sign").xor (word "child_refund_sign")
    assertions := assertions.push (.fieldMul sameSign changedSign (literal 0))
  else
    instructions := instructions ++ #[
      instruction "mark_difference" "Owned trail is at or above the saved rollback mark"
        (.sub64 (word "trail_top") (word "rollback_mark") (some false)),
      instruction "frontier_difference" "Journal frontier does not follow this halt"
        (.sub64 (word "clock") (word "previous_frontier") (some false))]
    for field in #["child_gas","return_owner","return_offset","return_length"] do
      assertions := assertions.push (.fieldMul exception (word field) (literal 0))
  let newDescriptor : Word256 := ⟨word "return_owner",word "return_offset",word "return_length",literal 0⟩
  let newSize : Word256 := ⟨word "return_length",literal 0,literal 0,literal 0⟩
  let mut receives := #[
    FrameProtocol.halt (word "run") (word "child_frame") (word "clock")
      (if success then literal 0 else word "status") (word "child_gas")
      (word "return_owner") (word "return_offset") (word "return_length"),
    #[literal 25,word "run",word "child_frame"],
    memory 3 (word "parent_frame") (word "result_index") (word "result_time") (Word256.ofPrefix "old_result"),
    memory 4 (word "parent_frame") (literal 0x101) (word "descriptor_time") (Word256.ofPrefix "old_descriptor"),
    memory 4 (word "parent_frame") (literal 0x3d) (word "size_time") (Word256.ofPrefix "old_size")]
  let mut sends := #[
    memory 3 (word "parent_frame") (word "result_index") (word "clock")
      ⟨literal (if success then 1 else 0),literal 0,literal 0,literal 0⟩,
    memory 4 (word "parent_frame") (literal 0x101) (word "clock") newDescriptor,
    memory 4 (word "parent_frame") (literal 0x3d) (word "clock") newSize]
  for cell in [:3] do
    let values := savedCells[cell]?.getD Word256.zero
    receives := receives.push (memory 4 (word "child_frame") (literal (0x110 + cell)) (word "saved_time") values)
    sends := sends.push (memory 4 (word "child_frame") (literal (0x110 + cell)) (word "clock") values)
  if success then
    for child in #[true,false] do
      let owner := if child then word "child_frame" else word "parent_frame"
      let oldValue := if child then word "child_refund" else word "parent_refund"
      let timestamp := if child then word "child_refund_time" else word "parent_refund_time"
      receives := receives.push (memory 4 owner (literal 0x103) timestamp ⟨oldValue,literal 0,literal 0,literal 0⟩)
      sends := sends.push (memory 4 owner (literal 0x103) (word "clock")
        ⟨if child then oldValue else word "refund_sum",literal 0,literal 0,literal 0⟩)
    sends := sends ++ #[parent.copyCursor (word "clock_next"),parent.savedControl]
  else
    receives := receives.push (JournalProtocol.head (word "run") (word "previous_frontier") (word "trail_top"))
    sends := sends ++ #[
      JournalProtocol.cursor (word "run") (word "clock_next") (word "trail_top") (word "rollback_mark") (word "child_frame"),
      parent.rollbackPending (word "rollback_mark")]
  return {
    name := if success then "frame_call_return_success" else "frame_call_return_failure"
    inputs := startInputs success
    instructions,assertions,outputs := #[],receives,sends }

def afterRollback : Source := Id.run do
  let parent : ParentResumption := {
    run := word "run",childFrame := word "child_frame",ticket := word "ticket",
    dispatch := word "parent_dispatch",parentFrame := word "parent_frame",code := word "parent_code",
    pc := word "parent_pc",hot := word "resumed_hot",codeSize := word "parent_code_size",
    returnOwner := word "return_owner",returnOffset := word "return_offset",
    copySize := word "copy_size",outputOffset := word "output_offset" }
  return {
    name := "frame_call_return_after_rollback"
    inputs := resumptionInputs ++ #[
      named "rollback_mark" "Saved child-entry journal head",
      named "rollback_clock" "Authenticated rollback completion timestamp"]
    instructions := #[instruction "ticket_difference" "Rollback completes strictly after the halt"
      (.sub64 (word "ticket") (word "rollback_clock") (some true))]
    assertions := #[],outputs := #[]
    receives := #[parent.rollbackPending (word "rollback_mark"),
      JournalProtocol.completion (word "run") (word "child_frame") (word "rollback_clock") (word "rollback_mark")]
    sends := #[JournalProtocol.head (word "run") (word "rollback_clock") (word "rollback_mark"),
      parent.copyCursor (word "rollback_clock"),parent.savedControl] }

def components : Except String (Array Source) := do
  return #[← start true,← start false,afterRollback]

end ZkEvm.WordDsl.FrameReturn
