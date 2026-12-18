import ZkEvm.WordDsl.JournalProtocol

/-! Explicit account and transaction-lifetime histories for CALL clients.
Account fields use one continuous block-state scope zero. Persistent slots
instead use the account's current storage epoch; transaction-local warmth
and lifecycle markers use the separately admitted transaction scope.

Account key 3 is VM lifecycle metadata, not an Ethereum RLP account field.
CREATE allocates a fresh nonrollback epoch and journals the field update;
reverting restores the previous field but never rewinds the epoch allocator.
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

/-- Existence is a canonical bit supplied by the source's admitted state.
Nonce, code handle and semantic code length retain their full word widths.
-/
def metadata (owner : Owner160) (timestamp nonce codeHandle codeSize existsFlag : Expr) : Array Expr :=
  field owner 2 timestamp ⟨nonce,codeHandle,codeSize,existsFlag⟩

/-- A separate full-word epoch, leaving all existing account fields intact.
The value names storage initialization/reset, independently of code owner.
Initial labels are assigned by block admission; fresh CREATE labels come
from a monotone nonrollback allocator, never restored_epoch + 1.
-/
def storageEpoch (owner : Owner160) (timestamp epoch : Expr) : Array Expr :=
  field owner 3 timestamp ⟨epoch,literal 0,literal 0,literal 0⟩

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
