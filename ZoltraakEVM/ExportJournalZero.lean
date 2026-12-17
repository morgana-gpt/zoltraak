import ZkEvm.Circuit.StorageOpcodes
import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.SelfDestruct
import ZkEvm.Circuit.LogOpcodes
import ZkEvm.Circuit.CallResolution
import ZkEvm.Circuit.CallEntry
import ZkEvm.Circuit.CreationPrecheck
import ZkEvm.Circuit.CreationEntry
import ZkEvm.Circuit.CreationReturn
import ZkEvm.Circuit.RootCreationReturn

open ZkEvm.Circuit

/-- Export only the 39 canonical-zero append components and rollback. -/
def journalZeroComponents : Except String (Array NamedCircuit) := do
  let candidates := #[← revertWord] ++ (← storageOpcodeWorkers) ++
    (← accountOpcodeWorkers) ++ (← selfDestructWorkers) ++ (← logOpcodeWorkers) ++
    (← callResolutionWorkers) ++ (← callEntryWorkers) ++ (← creationPrecheckWorkers) ++
    (← creationEntryWorkers) ++ (← creationReturnWorkers) ++ (← rootCreationReturnWorkers)
  let names := #[
    "revert_word",
    "opcode_TSTORE_0x5D_variant_1",
    "opcode_TSTORE_0x5D_pessimistic",
    "opcode_SLOAD_0x54_variant_2",
    "opcode_SLOAD_0x54_pessimistic",
    "opcode_SSTORE_0x55_variant_1",
    "opcode_SSTORE_0x55_variant_2",
    "opcode_SSTORE_0x55_pessimistic",
    "opcode_BALANCE_0x31_variant_2",
    "opcode_EXTCODESIZE_0x3B_variant_2",
    "opcode_EXTCODEHASH_0x3F_variant_2",
    "opcode_family_BALANCE_0x31__EXTCODESIZE_0x3B__EXTCODEHASH_0x3F_pessimistic",
    "opcode_EXTCODECOPY_0x3C_variant_2",
    "opcode_EXTCODECOPY_0x3C_variant_4",
    "opcode_EXTCODECOPY_0x3C_variant_6",
    "opcode_EXTCODECOPY_0x3C_pessimistic",
    "opcode_family_LOG0_0xA0_to_LOG4_0xA4_variant_1",
    "opcode_family_LOG0_0xA0_to_LOG4_0xA4_variant_2",
    "opcode_family_LOG0_0xA0_to_LOG4_0xA4_variant_3",
    "opcode_family_LOG0_0xA0_to_LOG4_0xA4_pessimistic",
    "opcode_SELFDESTRUCT_0xFF_variant_1",
    "opcode_SELFDESTRUCT_0xFF_variant_2",
    "opcode_SELFDESTRUCT_0xFF_variant_3",
    "opcode_SELFDESTRUCT_0xFF_variant_4",
    "call_resolve_target",
    "call_resolve_delegate",
    "helper_CALL_0xF1_entry_transfer",
    "helper_CALL_0xF1_entry_empty_transfer",
    "call_entry_plain_touched",
    "call_entry_empty_plain_touched",
    "helper_CALL_0xF1_entry_transfer_wrap_touch",
    "helper_CALL_0xF1_entry_empty_transfer_wrap_touch",
    "creation_creator_admit",
    "creation_target_collision",
    "creation_target_empty_plain",
    "creation_target_empty_transfer",
    "creation_target_entered_plain",
    "creation_target_entered_transfer",
    "creation_return_install",
    "root_creation_install"
  ]
  let mut result := #[]
  for name in names do
    let definitionsWithName := candidates.filter (fun component => component.name == name)
    let [component] := definitionsWithName.toList
      | throw s!"journal component {name}: expected one definition"
    result := result.push component
  return result

def main (arguments : List String) : IO Unit := do
  let [path] := arguments | throw (IO.userError "expected focused output path")
  let circuits ← match journalZeroComponents with
    | .ok circuits => pure circuits
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson circuits).compress ++ "\n")
