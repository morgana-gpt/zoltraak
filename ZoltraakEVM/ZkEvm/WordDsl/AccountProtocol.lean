import ZkEvm.WordDsl.JournalProtocol

/-! Explicit account and transaction-lifetime histories for CALL clients.
Account fields use one continuous block-state scope zero. Persistent slots
instead use the account's current storage epoch; transaction-local warmth
and lifecycle markers use the separately admitted transaction scope.

Account metadata key 2 packs code size/existence together and keeps the
persistent epoch as its fourth full word. That epoch is VM lifecycle metadata,
not an Ethereum RLP account field. CREATE allocates a fresh nonrollback epoch
and journals the metadata update; rollback never rewinds the allocator.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.AccountProtocol
open StackStep
open JournalProtocol (Owner160)

def blockScope : Expr := literal 0

private def keyWord (key : Nat) : Word256 :=
  ⟨literal key,literal 0,literal 0,literal 0⟩

/-- This constructor fixes account kind 16 and block scope zero. A caller
cannot accidentally use its storage epoch as the account-history scope.
-/
def field (owner : Owner160) (key : Nat) (timestamp : Expr) (value : Word256) : Array Expr :=
  JournalProtocol.kvRecord (literal 16) owner blockScope (keyWord key) timestamp value

def balance (owner : Owner160) (timestamp : Expr) (value : Word256) : Array Expr :=
  field owner 0 timestamp value

def codeHash (owner : Owner160) (timestamp : Expr) (value : Word256) : Array Expr :=
  field owner 1 timestamp value

def maximumRuntimeCodeSize : Nat := 24576

/-- The producer must admit the complete codeSize before packing it:
codeSize is below 2^32 and existsFlag is canonical zero or one. The epoch
names this storage owner's initialization, independently of executed code.
-/
def metadataPayload (nonce codeOwner codeSize existsFlag persistentEpoch : Expr) : Word256 :=
  ⟨nonce,codeOwner,codeSize.xor (existsFlag.scale (2 ^ 32)),persistentEpoch⟩

def metadata (owner : Owner160)
    (timestamp nonce codeOwner codeSize existsFlag persistentEpoch : Expr) : Array Expr :=
  field owner 2 timestamp (metadataPayload nonce codeOwner codeSize existsFlag persistentEpoch)

structure MetadataAdmission where
  instructions : Array Instruction
  assertions : Array Assertion

/-- Apply at the EVM account admission/deployment boundary to the original
full-word byte length, authenticated against the actual code object. No
slice/truncation precedes this guard. Generic code-loader objects may still
have full 64-bit lengths outside this EVM account boundary.
-/
def admitMetadata (registerPrefix : String) (fullCodeSize existsFlag : Expr) : MetadataAdmission := {
  instructions := #[instruction s!"{registerPrefix}_code_size_bound"
    "Admitted original account-code size is at most 24576 bytes"
    (.sub64 (literal maximumRuntimeCodeSize) fullCodeSize (some false))]
  assertions := #[.range existsFlag 1] }

structure MetadataView where
  instructions : Array Instruction
  assertions : Array Assertion
  nonce : Expr
  codeOwner : Expr
  codeSize : Expr
  existsFlag : Expr
  persistentEpoch : Expr

/-- One checked low-32 slice and Range33 enforce the complete packed word.
Its residual has only bit 32, so dividing by X^32 gives a canonical Boolean
existence view without allocating another flag. Account consumers retain
the original target's epoch even when code selection follows a delegate.
-/
def decodeMetadata (registerPrefix : String) (payload : Word256) : MetadataView := Id.run do
  let sizeName := s!"{registerPrefix}_code_size"
  let codeSize := word sizeName
  return {
    instructions := #[instruction sizeName "Decoded complete account code length, in 32 bits"
      (.slice payload.limb2 0 32)]
    assertions := #[.range payload.limb2 33]
    nonce := payload.limb0,codeOwner := payload.limb1,codeSize
    existsFlag := (payload.limb2.xor codeSize).scale (inverseBasisPower 32)
    persistentEpoch := payload.limb3 }

def warmth (owner : Owner160) (transactionScope timestamp warm : Expr) : Array Expr :=
  JournalProtocol.kvRecord (literal 14) owner transactionScope Word256.zero timestamp
    ⟨warm,literal 0,literal 0,literal 0⟩

/-- Kind 22 is transaction-local. Keys 0/1/2/3 respectively denote created,
destroyed, empty-touch and sticky RIPEMD-touch markers. A source checks or
constructs their canonical Boolean payloads before using these constructors.
-/
def lifecycle (owner : Owner160) (transactionScope : Expr) (key : Nat)
    (timestamp flag : Expr) : Array Expr :=
  JournalProtocol.kvRecord (literal 22) owner transactionScope (keyWord key) timestamp
    ⟨flag,literal 0,literal 0,literal 0⟩

end ZkEvm.WordDsl.AccountProtocol
