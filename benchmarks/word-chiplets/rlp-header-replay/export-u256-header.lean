import ZkEvm.WordDsl.Type2FeeValue
import ZkEvm.WordDsl.ImmutableInputDeclarations
open ZkEvm.WordDsl

def main : IO Unit := do
  let sources := RlpHeader.components ++ Type2Header.components ++ InputByteCount.components ++
    HeaderCountedData.components ++ TransactionHeader.components ++ Type2CountedData.components ++
    InputUInt64.components ++ Type2NonceGas.components ++
    InputUInt256.components ++ Type2FeeValue.components ++
    (match ImmutableInputDeclarations.components with | .ok value => value | .error error => panic! error)
  IO.println (Lean.toJson sources).compress
