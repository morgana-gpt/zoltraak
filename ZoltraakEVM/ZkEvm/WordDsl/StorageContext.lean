import ZkEvm.WordDsl.JournalProtocol

/-! The frame field 0x102 names the storage owner and generation and carries
the EVM static-call flag. Its four word limbs are aligned to avoid splitting
the generation across word boundaries. The owner is exactly 160 bits.
The actual frame-entry producer must initialize this payload; this module
only defines its format and the local constraints used by its consumers.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StorageContext
open StackStep

def inputs : Array NamedWord := #[
  named "storage_owner_low" "Storage owner address bits 0 through 63",
  named "storage_owner_middle" "Storage owner address bits 64 through 127",
  named "storage_owner_flags" "Storage owner bits 128 through 159, then static flag at bit 32",
  named "storage_generation" "Storage generation, one full 64-bit word",
  named "storage_context_time" "Previous timestamp of frame field 0x102"]

def payload : Word256 := ⟨word "storage_owner_low", word "storage_owner_middle",
  word "storage_owner_flags", word "storage_generation"⟩

def owner : JournalProtocol.Owner160 :=
  ⟨word "storage_owner_low", word "storage_owner_middle", word "storage_owner_high"⟩

def generation : Expr := word "storage_generation"

/-- Range 33 on the carrier and the checked low-32 slice make this a
canonical whole-word bit, without allocating a separate flag register. -/
def isStatic : Expr :=
  ((word "storage_owner_flags").xor (word "storage_owner_high")).scale (inverseBasisPower 32)

def instructions : Array Instruction := #[
  instruction "storage_owner_high" "Storage owner address bits 128 through 159"
    (.slice (word "storage_owner_flags") 0 32),
  instruction "storage_context_difference" "Storage context timestamp is strictly earlier than this opcode"
    (.sub64 (word "storage_context_time") (word "clock") (some true))]

def assertions : Array Assertion := #[.range (word "storage_owner_flags") 33]

def history (timestamp : Expr) : Array Expr :=
  memory 4 (word "frame") (literal 0x102) timestamp payload

/-- The KV endpoint uses the aligned owner/generation expressions directly.
The kind is a public namespace (11 persistent or 12 transient storage). -/
def kvHistory (kind : Nat) (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal kind) owner generation key timestamp value

end ZkEvm.WordDsl.StorageContext
