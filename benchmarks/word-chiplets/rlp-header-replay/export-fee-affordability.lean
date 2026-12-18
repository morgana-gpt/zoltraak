import ZkEvm.WordDsl.FeeAffordability
import ZkEvm.WordDsl.Type2AccessCounted
import ZkEvm.WordDsl.ImmutableInputDeclarations
open ZkEvm.WordDsl

def main : IO Unit := do
  let sources := RlpHeader.components ++ Type2Header.components ++ InputByteCount.components ++
    HeaderCountedData.components ++ TransactionHeader.components ++ Type2CountedData.components ++
    InputUInt64.components ++ Type2NonceGas.components ++
    InputUInt256.components ++ Type2FeeValue.components ++
    (match ImmutableInputDeclarations.components with | .ok value => value | .error error => panic! error) ++
    Type2AccessList.components ++ Type2AccessCounted.components ++ GasPriceProduct.components ++ FeeAffordability.components
  IO.println (Lean.toJson sources).compress
