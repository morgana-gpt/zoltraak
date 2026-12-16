import Lean

/-! Human-readable names for concrete opcode circuits. These strings are
catalogue/linker metadata; they do not change dispatch bytes or matrix IDs. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

/-- Mnemonic of a declared opcode byte. Families keep their member identities. -/
def opcodeMnemonic (opcode : Nat) : String :=
  if 0x60 ≤ opcode && opcode ≤ 0x7f then s!"PUSH{opcode - 0x5f}"
  else if 0x80 ≤ opcode && opcode ≤ 0x8f then s!"DUP{opcode - 0x7f}"
  else if 0x90 ≤ opcode && opcode ≤ 0x9f then s!"SWAP{opcode - 0x8f}"
  else if 0xa0 ≤ opcode && opcode ≤ 0xa4 then s!"LOG{opcode - 0xa0}"
  else match opcode with
    | 0x00 => "STOP"
    | 0x01 => "ADD"
    | 0x02 => "MUL"
    | 0x03 => "SUB"
    | 0x04 => "DIV"
    | 0x05 => "SDIV"
    | 0x06 => "MOD"
    | 0x07 => "SMOD"
    | 0x08 => "ADDMOD"
    | 0x09 => "MULMOD"
    | 0x0a => "EXP"
    | 0x0b => "SIGNEXTEND"
    | 0x10 => "LT"
    | 0x11 => "GT"
    | 0x12 => "SLT"
    | 0x13 => "SGT"
    | 0x14 => "EQ"
    | 0x15 => "ISZERO"
    | 0x16 => "AND"
    | 0x17 => "OR"
    | 0x18 => "XOR"
    | 0x19 => "NOT"
    | 0x1a => "BYTE"
    | 0x1b => "SHL"
    | 0x1c => "SHR"
    | 0x1d => "SAR"
    | 0x1e => "CLZ"
    | 0x20 => "KECCAK256"
    | 0x30 => "ADDRESS"
    | 0x31 => "BALANCE"
    | 0x32 => "ORIGIN"
    | 0x33 => "CALLER"
    | 0x34 => "CALLVALUE"
    | 0x35 => "CALLDATALOAD"
    | 0x36 => "CALLDATASIZE"
    | 0x37 => "CALLDATACOPY"
    | 0x38 => "CODESIZE"
    | 0x39 => "CODECOPY"
    | 0x3a => "GASPRICE"
    | 0x3b => "EXTCODESIZE"
    | 0x3c => "EXTCODECOPY"
    | 0x3d => "RETURNDATASIZE"
    | 0x3e => "RETURNDATACOPY"
    | 0x3f => "EXTCODEHASH"
    | 0x40 => "BLOCKHASH"
    | 0x41 => "COINBASE"
    | 0x42 => "TIMESTAMP"
    | 0x43 => "NUMBER"
    | 0x44 => "PREVRANDAO"
    | 0x45 => "GASLIMIT"
    | 0x46 => "CHAINID"
    | 0x47 => "SELFBALANCE"
    | 0x48 => "BASEFEE"
    | 0x49 => "BLOBHASH"
    | 0x4a => "BLOBBASEFEE"
    | 0x50 => "POP"
    | 0x51 => "MLOAD"
    | 0x52 => "MSTORE"
    | 0x53 => "MSTORE8"
    | 0x54 => "SLOAD"
    | 0x55 => "SSTORE"
    | 0x56 => "JUMP"
    | 0x57 => "JUMPI"
    | 0x58 => "PC"
    | 0x59 => "MSIZE"
    | 0x5a => "GAS"
    | 0x5b => "JUMPDEST"
    | 0x5c => "TLOAD"
    | 0x5d => "TSTORE"
    | 0x5e => "MCOPY"
    | 0x5f => "PUSH0"
    | 0xf0 => "CREATE"
    | 0xf1 => "CALL"
    | 0xf2 => "CALLCODE"
    | 0xf3 => "RETURN"
    | 0xf4 => "DELEGATECALL"
    | 0xf5 => "CREATE2"
    | 0xfa => "STATICCALL"
    | 0xfd => "REVERT"
    | 0xff => "SELFDESTRUCT"
    | _ => "UNKNOWN"

/-- At least two hexadecimal digits, with uppercase hex letters. -/
def opcodeHex (opcode : Nat) : String :=
  let digits := (String.ofList (Nat.toDigits 16 opcode)).toUpper
  "0x" ++ (if digits.length < 2 then "0" else "") ++ digits

def opcodeIdentity (opcode : Nat) : String :=
  s!"{opcodeMnemonic opcode}_{opcodeHex opcode}"

def opcodeComponentName (opcode : Nat) (suffix : String) : String :=
  s!"opcode_{opcodeIdentity opcode}_{suffix}"

def opcodeHelperName (opcode : Nat) (suffix : String) : String :=
  s!"helper_{opcodeIdentity opcode}_{suffix}"

/-- A physical body shared by an explicit, possibly noncontiguous opcode set. -/
def opcodeFamilyComponentName (opcodes : Array Nat) (suffix : String) : String :=
  "opcode_family_" ++ String.intercalate "__" (opcodes.toList.map opcodeIdentity) ++ "_" ++ suffix

/-- A physical body shared by every opcode in one contiguous range. -/
def opcodeRangeComponentName (first last : Nat) (suffix : String) : String :=
  s!"opcode_family_{opcodeIdentity first}_to_{opcodeIdentity last}_{suffix}"

end ZkEvm.Circuit
