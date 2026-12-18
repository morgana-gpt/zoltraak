import ZkEvm.WordDsl.Type2AccessCounted

/-! Production closure of the strongest checked type-2 byte/count header.

The three older standalone callers remain compile-time construction helpers,
but are not called by this root and are not exported here. All conformations
of reachable callable families and the owned byte-count protocol are retained.
The canonical catalogue already provides immutable-input declarations.

This proves conditional byte/count/fee arithmetic, not signature recovery,
world-state admission, affordability, prepayment or transaction execution.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.TransactionHeaderLibrary

def components : Array Source :=
  RlpHeader.components ++ Type2Header.components ++
  InputByteCount.components ++ HeaderCountedData.components ++
  TransactionHeader.components ++ InputUInt64.components ++
  InputUInt256.components ++ Type2AccessList.components ++
  Type2AccessCounted.components

end ZkEvm.WordDsl.TransactionHeaderLibrary
