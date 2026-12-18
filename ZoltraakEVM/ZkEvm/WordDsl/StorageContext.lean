import ZkEvm.WordDsl.JournalProtocol

/-! Frame field 0x102 separates the persistent account epoch from the
transaction-local resource scope. Both labels stay outside the hot context.
The owner is exactly 160 bits; the persistent epoch is a full 64-bit word.
The transaction scope is a fresh proof-local label below 2^31, not an EVM
transaction hash, nonce or account epoch.
The actual frame-entry producer must initialize this payload; this module
only defines its format and the local constraints used by its consumers.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StorageContext
open StackStep

def payloadInputs : Array NamedWord := #[
  named "storage_owner_low" "Storage owner address bits 0 through 63",
  named "storage_owner_middle" "Storage owner address bits 64 through 127",
  named "storage_owner_scope_flags" "Owner bits 128 through 159; static flag at bit 32; transaction scope at bits 33 through 63",
  named "storage_persistent_epoch" "Persistent account epoch, one full 64-bit word"]

def inputs : Array NamedWord := payloadInputs ++
  #[named "storage_context_time" "Previous timestamp of frame field 0x102"]

/-- Producers must check these ranges and authorize the fresh transaction
scope before constructing a context; the constructor alone proves neither. -/
def admissionAssertions (owner : JournalProtocol.Owner160)
    (staticFlag transactionScope : Expr) : Array Assertion :=
  #[.range owner.high 32, .range staticFlag 1, .range transactionScope 31]

def payloadFor (owner : JournalProtocol.Owner160)
    (staticFlag transactionScope persistentEpoch : Expr) : Word256 :=
  ⟨owner.low, owner.middle,
    (owner.high.xor (staticFlag.scale (2 ^ 32))).xor (transactionScope.scale (2 ^ 33)),
    persistentEpoch⟩

def payload : Word256 := ⟨word "storage_owner_low", word "storage_owner_middle",
  word "storage_owner_scope_flags", word "storage_persistent_epoch"⟩

def owner : JournalProtocol.Owner160 :=
  ⟨word "storage_owner_low", word "storage_owner_middle", word "storage_owner_high"⟩

def persistentEpoch : Expr := word "storage_persistent_epoch"

def isStatic : Expr := word "storage_static"

/-- Both checked low slices are removed before dividing by X^33. Every
remaining bit belongs to the 31-bit transaction scope, so no extra range
constraint or committed scope reconstruction is needed. -/
def transactionScope : Expr :=
  (((word "storage_owner_scope_flags").xor (word "storage_owner_high")).xor
    (isStatic.scale (2 ^ 32))).scale (inverseBasisPower 33)

def decodeInstructions : Array Instruction := #[
  instruction "storage_owner_high" "Storage owner address bits 128 through 159"
    (.slice (word "storage_owner_scope_flags") 0 32),
  instruction "storage_static" "Canonical static-call flag at bit 32 of the packed cold context"
    (.slice (word "storage_owner_scope_flags") 32 1)]

def historyInstructions : Array Instruction := #[
  instruction "storage_context_difference" "Storage context timestamp is strictly earlier than this opcode"
    (.sub64 (word "storage_context_time") (word "clock") (some true))]

def instructions : Array Instruction := decodeInstructions ++ historyInstructions

def assertions : Array Assertion := #[]

def history (timestamp : Expr) : Array Expr :=
  memory 4 (word "frame") (literal 0x102) timestamp payload

def persistentHistory (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal 11) owner persistentEpoch key timestamp value

def transientHistory (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal 12) owner transactionScope key timestamp value

def warmthHistory (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal 13) owner transactionScope key timestamp value

def originalHistory (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal 15) owner transactionScope key timestamp value

inductive UndoKind where
  | persistent | transient | warmth

def undoHeader : UndoKind → Word256
  | .persistent => JournalProtocol.header owner (literal 11) persistentEpoch
  | .transient => JournalProtocol.header owner (literal 12) transactionScope
  | .warmth => JournalProtocol.header owner (literal 13) transactionScope

end ZkEvm.WordDsl.StorageContext
