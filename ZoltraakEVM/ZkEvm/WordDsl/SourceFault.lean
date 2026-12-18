import ZkEvm.WordDsl.OpcodeSet

/-! Shared source-fault bodies check a real gas or stack-domain failure
before the current opcode executes. They update no resource history, keep
the incoming PC/height/paid memory extent, clear remaining gas and enter
one shared fault target. Completed operations followed by an undefined
next byte are a separate case and must retain their actual effects.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.SourceFault
open StackStep

def build (name : String) (opcode gasCost minimumHeight maximumHeight : Expr)
    (preInstructions : Array Instruction := #[]) (preAssertions : Array Assertion := #[]) : Source := Id.run do
  let hasMinimum := !minimumHeight.terms.isEmpty || minimumHeight.constant != 0
  let partialFault := if hasMinimum then
    ((word "gas_failed").xor (word "stack_too_short")).xor (word "gas_and_short")
    else word "gas_failed"
  let failed := (partialFault.xor (word "stack_too_tall")).xor (word "partial_and_tall")
  return {
    name
    inputs := executionInputs ++ #[named "source_opcode" "Actual checked source-fault opcode byte"]
    instructions := preInstructions ++ #[
      instruction "remaining_gas" "Incoming remaining gas, before any operation"
        (.slice (word "hot") 0 32),
      instruction "stack_height" "Incoming stack height, before any operation"
        (.slice (word "hot") 32 11),
      instruction "gas_failed" "Canonical flag for insufficient base gas"
        (.lessThan #[word "remaining_gas"] #[gasCost])] ++
      (if hasMinimum then #[instruction "stack_too_short" "Canonical flag for stack underflow"
        (.lessThan #[word "stack_height"] #[minimumHeight])] else #[]) ++ #[
      instruction "stack_too_tall" "Canonical flag for an invalid height or stack overflow"
        (.lessThan #[maximumHeight] #[word "stack_height"])] ++
      (if hasMinimum then #[instruction "gas_and_short" "Product used to OR the first two canonical fault flags"
        (.fieldMul (word "gas_failed") (word "stack_too_short"))] else #[]) ++ #[
      instruction "partial_and_tall" "Product used to OR the third canonical fault flag"
        (.fieldMul partialFault (word "stack_too_tall")),
      instruction "positive_clock_difference" "Fault visits start at a positive opcode timestamp"
        (.sub64 (word "clock") (literal 1) (some false)),
      instruction "clock_next" "Timestamp after the failed opcode visit; overflow forbidden"
        (.add64 (word "clock") (literal 1) (some false))]
    assertions := preAssertions ++ #[.equal failed (literal 1)]
    outputs := #[]
    receives := #[control opcode (word "clock") (word "pc") (word "hot")]
    sends := #[control (literal 65536) (word "clock_next") (word "pc")
      ((word "hot").xor (word "remaining_gas"))] }

private def checkedGroup (name : String) (allowed : Array Nat)
    (gasCost minimumHeight maximumHeight : Nat)
    (conditionalValues : Option (Nat × Nat × Nat) := none) : Except String Source := do
  let opcode := word "source_opcode"
  let lookup ← OpcodeSet.fragment "fault_opcode" opcode allowed
  let (cost, minimum) := match conditionalValues with
    | none => (literal gasCost, literal minimumHeight)
    | some (selectorOpcode, alternateCost, alternateMinimum) =>
      let selector := lookup.selector selectorOpcode
      ((literal gasCost).xor (selector.scale (Nat.xor gasCost alternateCost)),
       (literal minimumHeight).xor (selector.scale (Nat.xor minimumHeight alternateMinimum)))
  return build name opcode cost minimum (literal maximumHeight) lookup.instructions lookup.assertions

private def stackDepthGroup : Source := Id.run do
  let ordinal := (word "source_opcode").xor (literal 0x80)
  let swap := word "is_swap"
  return build "opcode_family_DUP1_0x80_to_SWAP16_0x9F_source_fault" (word "source_opcode")
    (literal 3) (word "required_height") ((literal 1023).xor (swap.scale 2047)) #[
      instruction "depth_ordinal" "Low four-bit DUP/SWAP depth ordinal" (.slice ordinal 0 4),
      instruction "is_swap" "Canonical flag distinguishing the SWAP half of the opcode range"
        (.slice ordinal 4 1),
      instruction "required_height" "DUP needs ordinal plus one; SWAP needs ordinal plus two"
        (.add64 (word "depth_ordinal") ((literal 1).xor (swap.scale 3)) (some false))]
    #[.range ordinal 5]

def components : Except String (Array Source) := do
  let binary ← checkedGroup
    "opcode_family_ADD_0x01__SUB_0x03__LT_0x10__GT_0x11__SLT_0x12__SGT_0x13__EQ_0x14__AND_0x16__OR_0x17__XOR_0x18__BYTE_0x1A__SHL_0x1B__SHR_0x1C__SAR_0x1D_source_fault"
    #[0x01,0x03,0x10,0x11,0x12,0x13,0x14,0x16,0x17,0x18,0x1a,0x1b,0x1c,0x1d]
    3 2 1024
  let unary ← checkedGroup "opcode_family_ISZERO_0x15__NOT_0x19__CALLDATALOAD_0x35_source_fault"
    #[0x15,0x19,0x35] 3 1 1024
  let fiveGas ← checkedGroup "opcode_family_MUL_0x02__SIGNEXTEND_0x0B__CLZ_0x1E_source_fault"
    #[0x02,0x0b,0x1e] 5 2 1024 (some (0x1e,5,1))
  let getters ← checkedGroup
    "opcode_family_ADDRESS_0x30__ORIGIN_0x32__CALLER_0x33__CALLVALUE_0x34__CALLDATASIZE_0x36__CODESIZE_0x38__GASPRICE_0x3A__RETURNDATASIZE_0x3D__COINBASE_0x41__TIMESTAMP_0x42__NUMBER_0x43__PREVRANDAO_0x44__GASLIMIT_0x45__CHAINID_0x46__BASEFEE_0x48__BLOBBASEFEE_0x4A__PC_0x58__MSIZE_0x59__GAS_0x5A__PUSH0_0x5F_source_fault"
    #[0x30,0x32,0x33,0x34,0x36,0x38,0x3a,0x3d,0x41,0x42,0x43,0x44,0x45,0x46,0x48,0x4a,0x58,0x59,0x5a,0x5f]
    2 0 1023
  let push := build "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_source_fault" (word "source_opcode")
    (literal 3) (literal 0) (literal 1023) #[]
    #[.range ((word "source_opcode").xor (literal 0x60)) 5]
  let jumps ← checkedGroup "opcode_family_JUMP_0x56__JUMPI_0x57_source_fault"
    #[0x56,0x57] 8 1 1024 (some (0x57,10,2))
  let indexed ← checkedGroup "opcode_family_BLOCKHASH_0x40__BLOBHASH_0x49_source_fault"
    #[0x40,0x49] 20 1 1024 (some (0x49,3,1))
  let control ← checkedGroup "opcode_family_POP_0x50__JUMPDEST_0x5B_source_fault"
    #[0x50,0x5b] 2 1 1024 (some (0x5b,1,0))
  return #[binary,unary,fiveGas,getters,push,stackDepthGroup,jumps,indexed,control]

end ZkEvm.WordDsl.SourceFault
