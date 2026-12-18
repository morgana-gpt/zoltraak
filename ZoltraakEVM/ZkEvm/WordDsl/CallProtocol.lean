import ZkEvm.WordDsl.AccountProtocol

/-! Compact named CALL preparation/resolution interfaces. These records
are resource payloads, not physical input layouts or inferred call arguments.
Source producers establish each range and resource dependency explicitly.

The storage context is the admitted four-word owner/static/transaction-scope/
persistent-epoch record. The executed code owner may differ from the storage
owner, particularly under CALLCODE, DELEGATECALL and code delegation.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CallProtocol
open StackStep
open JournalProtocol (Owner160)

/-- Prepared CALL payload, 27 words. The packed parent hot word already
includes memory charges and the reserved result slot. requestedGas is the
exact bounded 33-bit view from CallGas.requestView. Empty input/output
ranges have canonical zero offsets, while their original stack offsets
are still authenticated before normalization.
-/
structure Prepared where
  run : Expr
  callTicket : Expr
  clock : Expr
  opcode : Expr
  parentFrame : Expr
  parentCode : Expr
  parentPC : Expr
  parentHot : Expr
  parentCodeSize : Expr
  parentDispatch : Expr
  storageContext : Word256
  target : Owner160
  requestedGas : Expr
  /-- The explicit CALL/CALLCODE amount; zero for DELEGATECALL/STATICCALL. -/
  explicitValue : Word256
  inputOffset : Expr
  inputLength : Expr
  outputOffset : Expr
  outputLength : Expr
  failed : Expr

def Prepared.fields (prepared : Prepared) : Array Expr :=
  #[prepared.run,prepared.callTicket,prepared.clock,prepared.opcode,
    prepared.parentFrame,prepared.parentCode,prepared.parentPC,prepared.parentHot,
    prepared.parentCodeSize,prepared.parentDispatch] ++ prepared.storageContext.toArray ++
    prepared.target.toArray ++ #[prepared.requestedGas] ++ prepared.explicitValue.toArray ++
    #[prepared.inputOffset,prepared.inputLength,prepared.outputOffset,prepared.outputLength,prepared.failed]

def Prepared.message (prepared : Prepared) : Array Expr :=
  #[literal 28] ++ prepared.fields

/-- Resolved CALL payload, 36 words. childStorageEpoch names the selected
storage owner: the parent's epoch for CALLCODE/DELEGATECALL and the target
account's authenticated kind-16/key-3 value for CALL/STATICCALL. It must
never be replaced by an executed or delegated code owner's epoch.

recipientMetadata is the original target's [nonce,code handle,size,exists]
record, used by value-transfer/touch effects; it is independent of execution
code selection. isNative and emptyTouch are canonical source-derived flags.
-/
structure Resolved where
  prepared : Prepared
  executedCodeOwner : Expr
  executedCodeSize : Expr
  isNative : Expr
  emptyTouch : Expr
  childStorageEpoch : Expr
  recipientMetadata : Word256

def Resolved.fields (resolved : Resolved) : Array Expr :=
  resolved.prepared.fields ++ #[resolved.executedCodeOwner,resolved.executedCodeSize,
    resolved.isNative,resolved.emptyTouch,resolved.childStorageEpoch] ++ resolved.recipientMetadata.toArray

def Resolved.message (resolved : Resolved) : Array Expr :=
  #[literal 29] ++ resolved.fields

/-- One-level delegated-code lookup, 35 words. The selected storage epoch
is inherited from the original target resolution, before code delegation.
Only code metadata is read at the delegate address; its account epoch is
irrelevant. No reserved code/touch fields are overloaded with address limbs.
-/
structure Delegated where
  prepared : Prepared
  delegateAddress : Owner160
  childStorageEpoch : Expr
  recipientMetadata : Word256

def Delegated.fields (delegated : Delegated) : Array Expr :=
  delegated.prepared.fields ++ delegated.delegateAddress.toArray ++
    #[delegated.childStorageEpoch] ++ delegated.recipientMetadata.toArray

def Delegated.message (delegated : Delegated) : Array Expr :=
  #[literal 31] ++ delegated.fields

end ZkEvm.WordDsl.CallProtocol
