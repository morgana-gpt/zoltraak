import ZkEvm.WordDsl.OpcodeSet
import ZkEvm.WordDsl.OpcodeDefined

/-! One pooled completed-next-fault body for POP and JUMPDEST. The current
opcode succeeds: it changes the real height, pays its gas, advances PC and
clock, and updates the fetched code-cell history. Only then does an
undefined fetched byte enter shared fault. No stack-cell read is needed
for POP, and no undefined byte receives its own component identifier.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CompletedControlFault
open StackStep

def source : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "control_opcode" opcode #[0x50,0x5b]
  let isPop := lookup.selector 0x50
  let charge := (literal 1).xor (isPop.scale (3 + 2 ^ 32))
  let maximumHeight := (literal 1024).xor (isPop.scale 2047)
  let next := OpcodeDefined.fragment "next_opcode" (word "fetched")
  let carries := ((word "hot").xor (charge.xor (literal (2 ^ 64 - 1)))).xor (word "hot_next")
  let index := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  return {
    name := "opcode_family_POP_0x50__JUMPDEST_0x5B_completed_next_fault"
    inputs := executionInputs ++ limbInputs "code_word" "Padded successor-code cell" ++ #[
      named "code_time" "Previous timestamp of the padded code cell",
      named "source_opcode" "Actual checked completed control opcode"]
    instructions := lookup.instructions ++ #[
      instruction "clock_next" "Timestamp after the completed opcode; overflow forbidden"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
        (.add64 (word "pc") (literal 1) (some false)),
      instruction "hot_next" "Actual completed-opcode gas charge and height update"
        (.sub64 (word "hot") charge (some false)),
      instruction "successor_height" "Actual height after the completed control opcode"
        (.slice (word "hot_next") 32 11),
      instruction "height_bound_difference" "POP successor at most 1023; JUMPDEST height at most 1024"
        (.sub64 maximumHeight (word "successor_height") (some false)),
      instruction "pc_low" "Successor byte offset in its padded code cell"
        (.slice (word "pc") 0 5),
      instruction "fetched" "Actual fetched successor opcode byte"
        (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
      instruction "code_difference" "Previous code timestamp must be strictly earlier"
        (.sub64 (word "code_time") (word "clock") (some true)),
      instruction "charged_gas" "Real remaining gas before exceptional halt discards it"
        (.slice (word "hot_next") 0 32)] ++ next.instructions
    assertions := lookup.assertions ++ next.assertions ++ #[
      .and64 carries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43)),
      .equal next.isDefined (literal 0)]
    outputs := #[]
    receives := #[
      control opcode (word "clock") (word "pc") (word "hot"),
      memory 5 (word "code") index (word "code_time") (Word256.ofPrefix "code_word")]
    sends := #[
      control (literal 65536) (word "clock_next") (word "pc_next")
        ((word "hot_next").xor (word "charged_gas")),
      memory 5 (word "code") index (word "clock") (Word256.ofPrefix "code_word")] }

def components : Except String (Array Source) := do return #[← source]

end ZkEvm.WordDsl.CompletedControlFault
