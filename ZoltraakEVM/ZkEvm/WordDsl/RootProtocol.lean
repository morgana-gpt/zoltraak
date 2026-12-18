import ZkEvm.WordDsl.FrameProtocol
import ZkEvm.WordDsl.JournalProtocol

/-! Root-message ownership, before irreversible transaction accounting.
Channels 114/115/116 are the lease, suspended failure and message outcome.
Their producers/consumers must be closed under the stated ownership contract;
constructing a packet expression is not authority to initialize a root.
No transaction-accounting completion or lifecycle job is introduced here.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.RootProtocol
open StackStep

/-- A transaction's root identity and admitted clock bounds. Transaction
scope is independent of both the execution run and persistent account epoch.
The source using this structure must enforce its bounds. -/
structure TransactionRoot where
  run : Expr
  transactionScope : Expr
  rootFrame : Expr
  transactionStartClock : Expr
  transactionFinalClock : Expr
  blockFinalClock : Expr

def TransactionRoot.toArray (root : TransactionRoot) : Array Expr :=
  #[root.run, root.transactionScope, root.rootFrame, root.transactionStartClock,
    root.transactionFinalClock, root.blockFinalClock]

/-- Ordinary terminal-root authority, issued after irreversible preparation
and before reversible root-message effects. The mark comes from the actual
incoming head. That issuer remains missing; the boundary is conditional.
A raw constructor halt is not a terminal root result. A future CREATE path
must escrow the captured mark and validate deployment before releasing a
terminal halt and this lease; it must not expose the lease to raw constructor
halt 16. No CREATE issuer or finalizer is provided by this family. -/
structure RootLease where
  root : TransactionRoot
  rollbackMark : Expr

def RootLease.packet (lease : RootLease) : Array Expr :=
  #[literal 114] ++ lease.root.toArray ++ #[lease.rollbackMark]

/-- Immutable RAM view, matching the existing halt-16 payload exactly.
There is no namespace selector in this interface. -/
structure ReturnedRam where
  owner : Expr
  offset : Expr
  length : Expr

def ReturnedRam.toArray (view : ReturnedRam) : Array Expr :=
  #[view.owner, view.offset, view.length]

/-- Private continuation emitted only when the leased root starts rollback.
It is not an external saved-result hint and cannot itself complete rollback. -/
structure RootFailurePending where
  root : TransactionRoot
  status : Expr
  remainingGas : Expr
  returnedRam : ReturnedRam
  rollbackMark : Expr

def RootFailurePending.packet (pending : RootFailurePending) : Array Expr :=
  #[literal 115] ++ pending.root.toArray ++ #[pending.status, pending.remainingGas] ++
    pending.returnedRam.toArray ++ #[pending.rollbackMark]

/-- Actual message completion, not full transaction settlement.
The journal head is suspended: retainedTop is owned here and no live head
is emitted until the future accounting/cleanup chain completes.
rawRefund is the root-frame message refund delta on success, zero on failure.
Prepayment, prelude refund baseline, refund caps and fees remain separate. -/
structure RootMessageOutcome where
  root : TransactionRoot
  clock : Expr
  status : Expr
  remainingGas : Expr
  returnedRam : ReturnedRam
  rawRefund : Expr
  retainedTop : Expr

def RootMessageOutcome.packet (outcome : RootMessageOutcome) : Array Expr :=
  #[literal 116] ++ outcome.root.toArray ++
    #[outcome.clock, outcome.status, outcome.remainingGas] ++ outcome.returnedRam.toArray ++
    #[outcome.rawRefund, outcome.retainedTop]

end ZkEvm.WordDsl.RootProtocol
