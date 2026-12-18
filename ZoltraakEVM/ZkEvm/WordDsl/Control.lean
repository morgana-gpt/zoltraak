import ZkEvm.WordDsl.StackStep

/-! Direct word source for POP, JUMPDEST, STOP and the shared fault target.
POP changes only height, so it creates no stack-cell interaction. Sequential
fetch uses the authenticated padded code view. Halt emits the existing frame
manager message; commit/rollback belongs to that resource protocol.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Control
open StackStep

private def sequential (pop : Bool) : Source := Id.run do
  let opcode := if pop then 0x50 else 0x5b
  let charge := if pop then 2 + 2 ^ 32 else 1
  let carryTaps := if pop then 2 ^ 32 + 2 ^ 43 else 2 ^ 32
  let instructions := #[
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after the successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Immediate gas charge and net stack-height change"
      (.sub64 (word "hot") (literal charge) (some false)),
    instruction "successor_height" "Stack height after POP or JUMPDEST"
      (.slice (word "hot_next") 32 11)] ++
    (if pop then #[] else #[instruction "height_bound_difference" "Require stack height at most 1024"
      (.sub64 (literal 1024) (word "successor_height") (some false))]) ++ #[
    instruction "pc_low" "Byte position within the current padded code block"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Successor opcode byte"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "code_difference" "Previous code timestamp must be strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true))]
  let incomingCarries := ((word "hot").xor (literal (Nat.xor (2 ^ 64 - 1) charge))).xor (word "hot_next")
  let assertions := #[Assertion.and64 incomingCarries (literal carryTaps) (literal carryTaps)] ++
    (if pop then #[Assertion.range (word "successor_height") 10] else #[])
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  return {
    name := if pop then "opcode_POP_0x50_variant_1" else "opcode_JUMPDEST_0x5B_variant_1"
    inputs := executionInputs ++ limbInputs "code_word" "Current padded 32-byte code block" ++
      #[named "code_time" "Previous timestamp of the code cell"]
    instructions, assertions, outputs := #[]
    receives := #[control (literal opcode) (word "clock") (word "pc") (word "hot"),
      memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")]
    sends := #[control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next"),
      memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")] }

def pop : Source := sequential true
def jumpdest : Source := sequential false

private def haltMessage (fault : Bool) : Array Expr :=
  #[literal 16, word "run", word "frame", word "clock", literal (if fault then 2 else 0),
    if fault then literal 0 else word "remaining_gas", literal 0, literal 0, literal 0]

/-- A fault enters one private target, not one component per undefined byte. -/
def halt (fault : Bool) : Source := {
  name := if fault then "shared_fault" else "opcode_STOP_0x00_variant_1"
  inputs := executionInputs
  instructions := if fault then #[] else #[
    instruction "remaining_gas" "Remaining gas from the packed execution record"
      (.slice (word "hot") 0 32)]
  assertions := #[], outputs := #[]
  receives := #[control (literal (if fault then 65536 else 0)) (word "clock") (word "pc") (word "hot")]
  sends := #[haltMessage fault] }

def components : Array Source := #[pop, jumpdest, halt false, halt true]

end ZkEvm.WordDsl.Control
