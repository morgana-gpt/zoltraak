import ZkEvm.WordDsl.OpcodeSet

/-! Fifteen two-gas environment reads share one checked opcode source.
Frame fields use namespace 4 and the current frame owner; global fields
use namespace 6 and the execution owner. The field value is an authenticated
four-limb history payload, not a host-supplied semantic oracle.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Environment
open StackStep

def allowed : Array Nat :=
  #[0x30,0x32,0x33,0x34,0x36,0x3a,0x3d,0x41,0x42,0x43,0x44,0x45,0x46,0x48,0x4a]

private def fieldMessage (space owner timestamp : Expr) : Array Expr :=
  #[literal 1, space, owner, word "source_opcode", timestamp] ++
    (Word256.ofPrefix "field_value").toArray

def source : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "environment_opcode" opcode allowed
  let frameField := #[0x30,0x33,0x34,0x36,0x3d].foldl
    (fun selector byte => selector.xor (lookup.selector byte)) (literal 0)
  let owner := (word "run").xor (word "owner_difference")
  let space := (literal 6).xor (frameField.scale 2)
  return StackStep.push
    "opcode_family_ADDRESS_0x30__ORIGIN_0x32__CALLER_0x33__CALLVALUE_0x34__CALLDATASIZE_0x36__GASPRICE_0x3A__RETURNDATASIZE_0x3D__COINBASE_0x41__TIMESTAMP_0x42__NUMBER_0x43__PREVRANDAO_0x44__GASLIMIT_0x45__CHAINID_0x46__BASEFEE_0x48__BLOBBASEFEE_0x4A_variant_1"
    opcode 2 {
      extraInputs := limbInputs "field_value" "Environment field value" ++ #[
        named "field_time" "Previous timestamp of the environment field",
        named "source_opcode" "Actual checked environment opcode byte"]
      instructions := lookup.instructions ++ #[
        instruction "owner_difference" "Select frame owner for frame fields and execution owner otherwise"
          (.fieldMul frameField ((word "frame").xor (word "run"))),
        instruction "field_difference" "Previous environment field timestamp must be strictly earlier"
          (.sub64 (word "field_time") (word "clock") (some true))]
      assertions := lookup.assertions
      result := Word256.ofPrefix "field_value"
      extraReceives := #[fieldMessage space owner (word "field_time")]
      extraSends := #[fieldMessage space owner (word "clock")] }

def components : Except String (Array Source) := do return #[← source]

end ZkEvm.WordDsl.Environment
